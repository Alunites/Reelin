//! "Server on the NAS" (D-78, mockup 36f): Cleis signs in to the NAS over SSH, finds what it
//! runs, puts Seamline Server there and creates the organization.
//!
//! - QNAP (QTS, QuTS hero): the Seamline Server package (.qpkg) is sent and installed with
//!   `sh SeamlineServer.qpkg`; it shows in App Center and QTS starts it with the NAS. The
//!   organization's data lives on the default volume (`SeamlineServer.sh data`).
//! - Another Linux with systemd (Synology, a server): the static `seamline-server` goes to
//!   `/usr/local/bin`, its service is installed (`seamline-server install`, a system account).
//! - Otherwise: in the account's home, started now (not at boot): said to the user.
//!
//! Nothing is added to the NAS for Cleis (no Docker, no package manager). The password is used
//! for this connection only (and `sudo`), never kept.

use crate::remote::Secret;
use russh::ChannelMsg;
use russh::client;
use russh::keys::{HashAlg, PrivateKeyWithHashAlg, PublicKeyOrCertificate, decode_secret_key};
use russh_sftp::client::SftpSession;
use std::sync::{Arc, Mutex};
use std::time::Duration;

/// Where Seamline Server is put.
#[derive(Clone, Debug)]
pub struct Nas {
    pub host: String,
    pub port: u16,
    pub user: String,
    pub secret: Secret,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum System {
    Qnap,
    Systemd,
    /// No way to start with the system that Cleis knows: started now, in the account's home.
    Plain,
    /// macOS: a launchd daemon (mockup 60b).
    Mac,
    /// Windows with its OpenSSH server: a Windows service and its firewall rule (mockup 60b).
    Windows,
}

/// What the NAS runs (read before anything is installed).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Found {
    pub system: System,
    /// `x86_64` or `arm_64` (QNAP's names; the packages are named after them).
    pub arch: &'static str,
    pub root: bool,
    /// The SSH server's key, as shown to the user (SHA256:…).
    pub host_key: String,
    /// Mockup 61a: where the organization's data goes unless another folder is chosen.
    pub data: String,
}

/// A disk (a mounted file system, a Windows drive) of the machine (mockup 61b).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Disk {
    pub name: String,
    pub mount: String,
    pub free: u64,
    pub total: u64,
}

/// `df -Pk` read: the file systems worth keeping data on (1 GiB or more, not the system's own
/// ones); `labels`: QNAP's names of its volumes (`/share/<name>` links), by mount point.
pub fn read_df(text: &str, labels: &[(String, String)]) -> Vec<Disk> {
    let skip_fs = [
        "tmpfs", "devtmpfs", "overlay", "none", "udev", "map", "devfs", "shm",
    ];
    let skip_mount = [
        "/boot",
        "/dev",
        "/run",
        "/sys",
        "/proc",
        "/snap",
        "/var/lib/docker",
        "/System/Volumes/VM",
        "/System/Volumes/Preboot",
        "/System/Volumes/Update",
        "/System/Volumes/xarts",
        "/System/Volumes/iSCPreboot",
        "/System/Volumes/Hardware",
        "/private/var/vm",
        "/mnt/HDA_ROOT",
        "/mnt/ext",
        "/mnt/boot_config",
    ];
    let mut out: Vec<Disk> = vec![];
    for line in text.lines().skip(1) {
        let f: Vec<&str> = line.split_whitespace().collect();
        if f.len() < 6 {
            continue;
        }
        let (Ok(blocks), Ok(avail)) = (f[1].parse::<u64>(), f[3].parse::<u64>()) else {
            continue;
        };
        let mount = f[5..].join(" ");
        if blocks * 1024 < 1 << 30
            || skip_fs.iter().any(|x| f[0].starts_with(x))
            || skip_mount
                .iter()
                .any(|m| mount == *m || mount.starts_with(&format!("{m}/")))
            || out.iter().any(|d| d.mount == mount)
        {
            continue;
        }
        let name = labels
            .iter()
            .find(|(_, m)| *m == mount)
            .map(|(n, _)| n.clone())
            .unwrap_or_else(|| match mount.rsplit('/').next() {
                Some("") | None => "/".into(),
                Some(n) => n.to_owned(),
            });
        out.push(Disk {
            name,
            mount,
            free: avail * 1024,
            total: blocks * 1024,
        });
    }
    out
}

/// The folders of a listing (`E <name>` empty, `F <name>` not).
pub fn read_folders(text: &str) -> Vec<(String, bool)> {
    let mut v: Vec<(String, bool)> = text
        .lines()
        .filter_map(|l| {
            let (k, n) = l.trim_end().split_once(' ')?;
            (!n.is_empty() && (k == "E" || k == "F")).then(|| (n.to_owned(), k == "E"))
        })
        .collect();
    v.sort_by_key(|(n, _)| n.to_lowercase());
    v
}

/// What a PowerShell string holds, quoted ('' inside).
fn ps_quote(s: &str) -> String {
    format!("'{}'", s.replace('\'', "''"))
}

/// Mockup 61b: the disks of the machine.
pub fn disks(nas: &Nas, found: &Found) -> Result<Vec<Disk>, String> {
    runtime()?.block_on(async {
        let (s, _) = connect(nas).await?;
        if found.system == System::Windows {
            let out = exec(
                &s,
                "powershell -NoProfile -Command \"Get-PSDrive -PSProvider FileSystem | ForEach-Object { $_.Name + '|' + $_.Root + '|' + $_.Free + '|' + ($_.Used + $_.Free) }\"",
                None,
            )
            .await?;
            return Ok(out
                .stdout
                .lines()
                .filter_map(|l| {
                    let f: Vec<&str> = l.trim().split('|').collect();
                    let (free, total) = (f.get(2)?.parse().ok()?, f.get(3)?.parse::<u64>().ok()?);
                    (total > 0).then(|| Disk {
                        name: format!("{}:", f[0]),
                        mount: f[1].to_owned(),
                        free,
                        total,
                    })
                })
                .collect());
        }
        let df = exec(&s, "df -Pk 2>/dev/null", None).await?;
        let labels = if found.system == System::Qnap {
            let l = exec(
                &s,
                "for l in /share/*; do [ -L \"$l\" ] && printf '%s|%s\\n' \"${l##*/}\" \"$(readlink -f \"$l\")\"; done 2>/dev/null",
                None,
            )
            .await?;
            l.stdout
                .lines()
                .filter_map(|x| x.split_once('|').map(|(a, b)| (a.to_owned(), b.to_owned())))
                .collect()
        } else {
            vec![]
        };
        Ok(read_df(&df.stdout, &labels))
    })
}

/// Mockup 61b: the folders in `path` (hidden ones left out), and whether each is empty.
pub fn folders(nas: &Nas, found: &Found, path: &str) -> Result<Vec<(String, bool)>, String> {
    runtime()?.block_on(async {
        let (s, _) = connect(nas).await?;
        let cmd = if found.system == System::Windows {
            format!(
                "powershell -NoProfile -Command \"Get-ChildItem -Directory -LiteralPath {} | ForEach-Object {{ if (@(Get-ChildItem -Force -LiteralPath $_.FullName).Count -eq 0) {{ 'E ' + $_.Name }} else {{ 'F ' + $_.Name }} }}\"",
                ps_quote(path)
            )
        } else {
            format!(
                "cd -- {} && for d in */; do [ -d \"$d\" ] || continue; n=${{d%/}}; if [ -z \"$(ls -A -- \"$n\" 2>/dev/null)\" ]; then echo \"E $n\"; else echo \"F $n\"; fi; done",
                quote(path)
            )
        };
        let out = exec(&s, &cmd, None).await?;
        if out.status != 0 && out.stdout.is_empty() {
            return Err(out.stderr.trim().lines().last().unwrap_or("cannot read").to_owned());
        }
        Ok(read_folders(&out.stdout))
    })
}

/// A change to a folder of the machine (mockup 61b).
pub enum FolderChange {
    Make,
    /// Only an empty one.
    Remove,
    RenameTo(String),
}

/// Mockup 61b: a folder made, an empty one taken away or renamed, with the rights the install
/// will have.
pub fn change_folder(
    nas: &Nas,
    found: &Found,
    path: &str,
    change: &FolderChange,
) -> Result<(), String> {
    runtime()?.block_on(async {
        let (s, _) = connect(nas).await?;
        let out = if found.system == System::Windows {
            let p = |x: &str| format!("\"{}\"", x.replace('/', "\\").replace('"', ""));
            let cmd = match change {
                FolderChange::Make => format!("cmd /c mkdir {}", p(path)),
                FolderChange::Remove => format!("cmd /c rmdir {}", p(path)),
                FolderChange::RenameTo(to) => format!("cmd /c move {} {}", p(path), p(to)),
            };
            exec(&s, &cmd, None).await?
        } else {
            let cmd = match change {
                FolderChange::Make => format!("mkdir -p -- {}", quote(path)),
                FolderChange::Remove => format!("rmdir -- {}", quote(path)),
                FolderChange::RenameTo(to) => {
                    format!("[ ! -e {t} ] && mv -- {} {t}", quote(path), t = quote(to))
                }
            };
            as_root(&s, nas, found.root || found.system == System::Plain, &cmd).await?
        };
        if out.status != 0 {
            return Err(out
                .stderr
                .trim()
                .lines()
                .last()
                .unwrap_or("refused")
                .to_owned());
        }
        Ok(())
    })
}

impl Found {
    /// File to send: the QNAP package, or the static server.
    pub fn package(&self, version: &str) -> String {
        match self.system {
            System::Qnap => format!("SeamlineServer_{version}_{}.qpkg", self.arch),
            System::Mac => format!("seamline-server-macos-{}", self.arch),
            System::Windows => "seamline-server.exe".into(),
            _ => format!("seamline-server-{}", self.arch),
        }
    }
}

/// Port Seamline Server listens on (its default).
pub const PORT: u16 = 8443;

struct Keep {
    seen: Arc<Mutex<String>>,
}

impl client::Handler for Keep {
    type Error = russh::Error;

    async fn check_server_key(
        &mut self,
        key: &PublicKeyOrCertificate,
    ) -> Result<bool, Self::Error> {
        if let Ok(mut s) = self.seen.lock() {
            *s = key.public_key().fingerprint(HashAlg::Sha256).to_string();
        }
        Ok(true)
    }
}

fn runtime() -> Result<tokio::runtime::Runtime, String> {
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|e| e.to_string())
}

async fn connect(nas: &Nas) -> Result<(client::Handle<Keep>, String), String> {
    let seen = Arc::new(Mutex::new(String::new()));
    let config = Arc::new(client::Config {
        inactivity_timeout: Some(Duration::from_secs(120)),
        ..Default::default()
    });
    let connect = client::connect(
        config,
        (nas.host.as_str(), nas.port),
        Keep { seen: seen.clone() },
    );
    let mut session = match tokio::time::timeout(Duration::from_secs(20), connect).await {
        Err(_) => return Err(format!("{}: no answer", nas.host)),
        Ok(Err(e)) => return Err(format!("{}: {e}", nas.host)),
        Ok(Ok(s)) => s,
    };
    let auth = if nas.secret.key.trim().is_empty() {
        session
            .authenticate_password(nas.user.clone(), nas.secret.token.clone())
            .await
    } else {
        let pass = (!nas.secret.token.is_empty()).then_some(nas.secret.token.as_str());
        let key = decode_secret_key(nas.secret.key.trim(), pass)
            .map_err(|e| format!("private key: {e}"))?;
        let hash = session
            .best_supported_rsa_hash()
            .await
            .ok()
            .flatten()
            .flatten();
        session
            .authenticate_publickey(
                nas.user.clone(),
                PrivateKeyWithHashAlg::new(Arc::new(key), hash),
            )
            .await
    }
    .map_err(|e| e.to_string())?;
    if !auth.success() {
        return Err(format!("{} refused the sign-in", nas.host));
    }
    let fp = seen.lock().map(|s| s.clone()).unwrap_or_default();
    Ok((session, fp))
}

/// A command's output and exit status.
struct Out {
    stdout: String,
    stderr: String,
    status: u32,
}

async fn exec(s: &client::Handle<Keep>, cmd: &str, stdin: Option<&str>) -> Result<Out, String> {
    let mut ch = s.channel_open_session().await.map_err(|e| e.to_string())?;
    ch.exec(true, cmd).await.map_err(|e| e.to_string())?;
    if let Some(input) = stdin {
        ch.data(input.as_bytes()).await.map_err(|e| e.to_string())?;
    }
    ch.eof().await.map_err(|e| e.to_string())?;
    let (mut out, mut err, mut status) = (Vec::new(), Vec::new(), None);
    while let Some(msg) = ch.wait().await {
        match msg {
            ChannelMsg::Data { data } => out.extend_from_slice(&data),
            ChannelMsg::ExtendedData { data, .. } => err.extend_from_slice(&data),
            ChannelMsg::ExitStatus { exit_status } => status = Some(exit_status),
            _ => {}
        }
    }
    Ok(Out {
        stdout: String::from_utf8_lossy(&out).into_owned(),
        stderr: String::from_utf8_lossy(&err).into_owned(),
        status: status.unwrap_or(255),
    })
}

/// A word for the remote shell, quoted.
pub fn quote(s: &str) -> String {
    format!("'{}'", s.replace('\'', r"'\''"))
}

/// Runs `script` with administrator rights: as is for root, else through `sudo` (QTS 5, DSM),
/// the password given on its input.
async fn as_root(
    s: &client::Handle<Keep>,
    nas: &Nas,
    root: bool,
    script: &str,
) -> Result<Out, String> {
    if root {
        exec(s, &format!("sh -c {}", quote(script)), None).await
    } else {
        let pw = format!("{}\n", nas.secret.token);
        exec(
            s,
            &format!("sudo -S -p '' sh -c {}", quote(script)),
            Some(&pw),
        )
        .await
    }
}

/// What the probe prints, read (one word per line).
pub fn read_probe(text: &str) -> Result<(System, &'static str, bool), String> {
    let words: Vec<&str> = text.lines().map(str::trim).collect();
    let arch = match words.first().copied().unwrap_or_default() {
        "x86_64" | "amd64" => "x86_64",
        "aarch64" | "arm64" => "arm_64",
        other => {
            return Err(format!(
                "Seamline Server does not run on this processor ({other})"
            ));
        }
    };
    let root = words.get(1).copied() == Some("0");
    let system = if words.contains(&"QNAP") {
        System::Qnap
    } else if words.contains(&"SYSTEMD") {
        System::Systemd
    } else {
        System::Plain
    };
    Ok((system, arch, root))
}

const PROBE: &str = "uname -m; id -u; \
    [ -f /etc/config/qpkg.conf ] && echo QNAP; \
    [ -d /run/systemd/system ] && command -v systemctl >/dev/null && echo SYSTEMD; true";

/// Signs in and looks at the NAS; nothing is changed.
pub fn probe(nas: &Nas) -> Result<Found, String> {
    runtime()?.block_on(async {
        let (s, host_key) = connect(nas).await?;
        // A Windows machine's shell has no `uname` (mockup 60b).
        let os = exec(&s, "uname -s", None).await?;
        if os.status != 0 || os.stdout.trim().is_empty() {
            let arch = exec(&s, "echo %PROCESSOR_ARCHITECTURE%", None).await?;
            return match arch.stdout.trim() {
                "AMD64" => {
                    let pd = exec(&s, "echo %ProgramData%", None).await?;
                    Ok(Found {
                        system: System::Windows,
                        arch: "x86_64",
                        root: true,
                        host_key,
                        data: format!(r"{}\SeamlineServer\data", pd.stdout.trim()),
                    })
                }
                other => Err(format!(
                    "Seamline Server does not run on this machine ({other})"
                )),
            };
        }
        let out = exec(&s, PROBE, None).await?;
        let (mut system, arch, root) = read_probe(&out.stdout)?;
        if os.stdout.trim() == "Darwin" {
            system = System::Mac;
        }
        // Mockup 61a: the usual data folder of this system.
        let data = match system {
            System::Qnap => {
                let v = exec(
                    &s,
                    "/sbin/getcfg SHARE_DEF defVolMP -f /etc/config/def_share.info",
                    None,
                )
                .await?;
                format!("{}/.seamline-server", v.stdout.trim())
            }
            System::Systemd => "/var/lib/seamline-server".into(),
            System::Mac => "/Library/Application Support/Seamline Server".into(),
            _ => {
                let h = exec(&s, "echo $HOME", None).await?;
                format!("{}/.seamline-server/data", h.stdout.trim())
            }
        };
        Ok(Found {
            system,
            arch,
            root,
            host_key,
            data,
        })
    })
}

/// The first administrator's invitation code, in what `seamline-server init` printed.
pub fn code_in(text: &str) -> Option<String> {
    text.lines()
        .map(str::trim)
        .find(|l| cleis_core::org::Invitation::parse(l).is_some())
        .map(str::to_owned)
}

/// Sends `package`, installs it, creates the organization `org` (its address: `host`) and starts
/// the server. Returns the first administrator's invitation code; `step` tells the progress.
///
/// D-181: with `copy`, the server file of an organization moved here takes the place of a new
/// organization (`seamline-server restore`); nothing is printed then (an empty code).
pub fn install(
    nas: &Nas,
    found: &Found,
    org: &str,
    package: &[u8],
    copy: Option<&[u8]>,
    data: Option<&str>,
    step: impl Fn(&'static str),
) -> Result<String, String> {
    if found.system == System::Windows {
        return install_windows(nas, org, package, copy, data, step);
    }
    // Mockup 61a: the data folder chosen on the machine, else the system's usual one.
    let chosen = data.map(quote);
    runtime()?.block_on(async {
        let (s, _) = connect(nas).await?;
        step("Sending Seamline Server");
        let tmp = "/tmp/cleis-install";
        exec(&s, &format!("mkdir -p {tmp} && chmod 700 {tmp}"), None).await?;
        let file = format!("{tmp}/{}", if found.system == System::Qnap {
            "SeamlineServer.qpkg"
        } else {
            "seamline-server"
        });
        {
            let ch = s.channel_open_session().await.map_err(|e| e.to_string())?;
            ch.request_subsystem(true, "sftp")
                .await
                .map_err(|e| e.to_string())?;
            let sftp = SftpSession::new(ch.into_stream())
                .await
                .map_err(|e| format!("SFTP: {e}"))?;
            let mut f = sftp
                .create(file.clone())
                .await
                .map_err(|e| format!("{file}: {e}"))?;
            use tokio::io::AsyncWriteExt;
            f.write_all(package)
                .await
                .map_err(|e| format!("{file}: {e}"))?;
            f.shutdown().await.map_err(|e| format!("{file}: {e}"))?;
            if let Some(db) = copy {
                let mut f = sftp
                    .create(format!("{tmp}/server.db.copy"))
                    .await
                    .map_err(|e| format!("server.db: {e}"))?;
                f.write_all(db).await.map_err(|e| format!("server.db: {e}"))?;
                f.shutdown().await.map_err(|e| format!("server.db: {e}"))?;
            }
            let _ = sftp.close().await;
        }
        let name = quote(org);
        let host = quote(&nas.host);
        let setup = match copy {
            Some(_) => format!("restore --data \"$D\" {tmp}/server.db.copy"),
            None => format!("init --data \"$D\" --org {name} --host {host}"),
        };
        let script = match found.system {
            System::Qnap => format!(
                "set -e
# A QPKG ends with status 10, installed or not: its start script tells.
sh {file} >/dev/null 2>&1 || true
[ -x /etc/init.d/SeamlineServer.sh ] || {{ echo 'App Center did not install Seamline Server' >&2; exit 4; }}
{qnap_data}
R=$(/sbin/getcfg SeamlineServer Install_Path -f /etc/config/qpkg.conf)
if [ -f \"$D/server.db\" ]; then echo 'An organization already lives on this NAS' >&2; exit 3; fi
mkdir -p \"$D\"
\"$R/seamline-server\" {setup}
/etc/init.d/SeamlineServer.sh start
rm -rf {tmp}",
                qnap_data = match &chosen {
                    // Kept where the start script reads it at every start (SeamlineServer.sh).
                    Some(d) => format!(
                        "D={d}\n/sbin/setcfg SeamlineServer Data \"$D\" -f /etc/config/qpkg.conf"
                    ),
                    None => "D=$(/etc/init.d/SeamlineServer.sh data)".into(),
                }
            ),
            System::Systemd => format!(
                "set -e
install -m 0755 {file} /usr/local/bin/seamline-server
D={d}
mkdir -p \"$D\"
if [ -f \"$D/server.db\" ]; then echo 'An organization already lives on this machine' >&2; exit 3; fi
/usr/local/bin/seamline-server {setup}
/usr/local/bin/seamline-server install --data \"$D\"
rm -rf {tmp}",
                d = chosen.clone().unwrap_or_else(|| "/var/lib/seamline-server".into())
            ),
            System::Mac => format!(
                "set -e
mkdir -p /usr/local/bin
install -m 0755 {file} /usr/local/bin/seamline-server
D={d}
if [ -f \"$D/server.db\" ]; then echo 'An organization already lives on this Mac' >&2; exit 3; fi
mkdir -p \"$D\"
/usr/local/bin/seamline-server {setup}
/usr/local/bin/seamline-server install --data \"$D\"
rm -rf {tmp}",
                d = chosen
                    .clone()
                    .unwrap_or_else(|| "'/Library/Application Support/Seamline Server'".into())
            ),
            System::Windows => String::new(),
            System::Plain => format!(
                "set -e
B=\"${{SEAMLINE_SERVER_HOME:-$HOME/.seamline-server}}\"; D={d}
mkdir -p \"$B\" \"$D\"
install -m 0755 {file} \"$B/seamline-server\"
if [ -f \"$D/server.db\" ]; then echo 'An organization already lives on this machine' >&2; exit 3; fi
\"$B/seamline-server\" {setup}
nohup \"$B/seamline-server\" run --data \"$D\" >\"$B/seamline-server.log\" 2>&1 </dev/null &
echo $! >\"$B/pid\"
rm -rf {tmp}",
                d = chosen.clone().unwrap_or_else(|| "\"$B/data\"".into())
            ),
        };
        step("Creating the organization");
        let root = found.root || found.system == System::Plain;
        let out = as_root(&s, nas, root, &script).await?;
        if out.status != 0 {
            let why = out
                .stderr
                .lines()
                .map(str::trim)
                .rfind(|l| !l.is_empty())
                .unwrap_or("installation failed")
                .to_owned();
            return Err(why);
        }
        if copy.is_some() {
            return Ok(String::new());
        }
        code_in(&out.stdout).ok_or_else(|| "no invitation code printed".into())
    })
}

/// A word for Windows' `cmd`, between double quotes (no quote inside).
fn cmd_quote(s: &str) -> String {
    format!("\"{}\"", s.replace(['"', '%', '^', '&', '|', '<', '>'], ""))
}

/// Windows (mockup 60b): the program sent to `%ProgramData%\\SeamlineServer` over SFTP, the
/// organization created there and the service installed (an administrator's account: its SSH
/// session is elevated).
fn install_windows(
    nas: &Nas,
    org: &str,
    package: &[u8],
    copy: Option<&[u8]>,
    data: Option<&str>,
    step: impl Fn(&'static str),
) -> Result<String, String> {
    runtime()?.block_on(async {
        let (s, _) = connect(nas).await?;
        step("Sending Seamline Server");
        let base = r"%ProgramData%\SeamlineServer";
        let mk = exec(&s, &format!(r#"cmd /c if not exist "{base}" mkdir "{base}""#), None).await?;
        if mk.status != 0 {
            return Err(mk.stderr.trim().to_owned());
        }
        let root = exec(&s, "echo %ProgramData%", None).await?;
        let pd = root.stdout.trim().replace('\\', "/");
        let dir = format!("/{pd}/SeamlineServer");
        {
            let ch = s.channel_open_session().await.map_err(|e| e.to_string())?;
            ch.request_subsystem(true, "sftp")
                .await
                .map_err(|e| e.to_string())?;
            let sftp = SftpSession::new(ch.into_stream())
                .await
                .map_err(|e| format!("SFTP: {e}"))?;
            use tokio::io::AsyncWriteExt;
            let mut f = sftp
                .create(format!("{dir}/seamline-server.exe"))
                .await
                .map_err(|e| format!("seamline-server.exe: {e}"))?;
            f.write_all(package).await.map_err(|e| e.to_string())?;
            f.shutdown().await.map_err(|e| e.to_string())?;
            if let Some(db) = copy {
                let mut f = sftp
                    .create(format!("{dir}/server.db.copy"))
                    .await
                    .map_err(|e| format!("server.db: {e}"))?;
                f.write_all(db).await.map_err(|e| e.to_string())?;
                f.shutdown().await.map_err(|e| e.to_string())?;
            }
            let _ = sftp.close().await;
        }
        step("Creating the organization");
        let data = data
            .map(|d| d.replace('/', r"\"))
            .unwrap_or_else(|| format!(r"{base}\data"));
        let setup = match copy {
            Some(_) => format!(r#"restore --data "{data}" "{base}\server.db.copy""#),
            None => format!(
                r#"init --data "{data}" --org {} --host {}"#,
                cmd_quote(org),
                cmd_quote(&nas.host)
            ),
        };
        let script = format!(
            r#"cmd /c if exist "{data}\server.db" (echo An organization already lives on this machine 1>&2 & exit 3) else ("{base}\seamline-server.exe" {setup} && "{base}\seamline-server.exe" install --data "{data}")"#
        );
        let out = exec(&s, &script, None).await?;
        if out.status != 0 {
            let why = out
                .stderr
                .lines()
                .map(str::trim)
                .rfind(|l| !l.is_empty())
                .unwrap_or("installation failed")
                .to_owned();
            return Err(why);
        }
        if copy.is_some() {
            return Ok(String::new());
        }
        code_in(&out.stdout).ok_or_else(|| "no invitation code printed".into())
    })
}

/// The file to send (`Found::package`): from `CLEIS_SERVER_PACKAGES` (a folder, for tests and
/// development builds), beside the app (`server/`, Windows installer), in the app's resources
/// (`Cleis.app/Contents/Resources/server`, D-109), or this version's release on GitHub: its server archive, checked against `SHA256SUMS` (D-108),
/// or, for a version released before it, the file itself and its `.sha256`.
pub fn package_bytes(file: &str) -> Result<Vec<u8>, String> {
    let local = std::env::var_os("CLEIS_SERVER_PACKAGES")
        .map(std::path::PathBuf::from)
        .into_iter()
        .chain(
            std::env::current_exe()
                .ok()
                .and_then(|e| e.parent().map(server_dirs))
                .into_iter()
                .flatten(),
        )
        .map(|d| d.join(file))
        .find(|p| p.is_file());
    if let Some(p) = local {
        return std::fs::read(&p).map_err(|e| format!("{}: {e}", p.display()));
    }
    // D-257: the server archive of the Seamline version this app was built with.
    let version = seamline_server::VERSION;
    let base = format!("{}/download/v{version}/", seamline_server::RELEASES);
    if let Ok(sums) = crate::update::download(&format!("{base}SHA256SUMS")) {
        let sums = String::from_utf8_lossy(&sums);
        let (name, line) = archive_in(&sums, version).ok_or("no server archive in this version")?;
        let entry = archive_entry(file).ok_or_else(|| format!("{file}: not a server file"))?;
        let archive = crate::update::download(&format!("{base}{name}"))?;
        crate::update::verify(&archive, line, name)?;
        return extract(&archive, &entry);
    }
    let bytes = crate::update::download(&format!("{base}{file}"))?;
    let sums = crate::update::download(&format!("{base}{file}.sha256"))?;
    crate::update::verify(&bytes, &String::from_utf8_lossy(&sums), file)?;
    Ok(bytes)
}

/// Where the app keeps the servers of a NAS, from the program's folder: `server/` beside it, or
/// the bundle's `Contents/Resources/server` when the program is `Contents/MacOS/Cleis`.
fn server_dirs(exe_dir: &std::path::Path) -> Vec<std::path::PathBuf> {
    let mut dirs = vec![exe_dir.join("server")];
    if exe_dir.ends_with("Contents/MacOS")
        && let Some(contents) = exe_dir.parent()
    {
        dirs.push(contents.join("Resources/server"));
    }
    dirs
}

/// The server archive of `version` in a `SHA256SUMS` file (`<hex>  <name>` lines): its name and
/// its line (D-108: `Seamline-Server-<version>-<commit>.zip`).
fn archive_in<'a>(sums: &'a str, version: &str) -> Option<(&'a str, &'a str)> {
    let prefix = format!("Seamline-Server-{version}-");
    sums.lines().find_map(|line| {
        let name = line.split_whitespace().nth(1)?.trim_start_matches('*');
        (name.starts_with(&prefix) && name.ends_with(".zip") && !name.contains('/'))
            .then_some((name, line))
    })
}

/// Where a file to send (`Found::package`) sits in the server archive, under its top folder.
fn archive_entry(file: &str) -> Option<String> {
    if file.starts_with("SeamlineServer_") && file.ends_with(".qpkg") && !file.contains('/') {
        return Some(format!("qnap/{file}"));
    }
    match file {
        "seamline-server-x86_64" => Some("linux-x64/seamline-server".into()),
        "seamline-server-arm_64" => Some("linux-arm64/seamline-server".into()),
        "seamline-server-macos-x86_64" => Some("macos-x64/seamline-server".into()),
        "seamline-server-macos-arm_64" => Some("macos-arm64/seamline-server".into()),
        "seamline-server.exe" => Some("windows-x64/seamline-server.exe".into()),
        _ => None,
    }
}

/// Largest file taken out of the server archive (a server is a few megabytes).
const MAX_ENTRY: u64 = 200 * 1024 * 1024;

/// One file of the server archive (`entry`, under the archive's top folder or at its root).
fn extract(archive: &[u8], entry: &str) -> Result<Vec<u8>, String> {
    use std::io::Read;
    let bad = |e: zip::result::ZipError| format!("server archive: {e}");
    let mut zip = zip::ZipArchive::new(std::io::Cursor::new(archive)).map_err(bad)?;
    let tail = format!("/{entry}");
    let top =
        |n: &str| n == entry || (n.ends_with(&tail) && !n[..n.len() - tail.len()].contains('/'));
    let name = zip
        .file_names()
        .filter_map(|n| n.ok().map(|n| n.into_owned()))
        .find(|n| top(n))
        .ok_or_else(|| format!("{entry} is not in the server archive"))?;
    let f = zip.by_name(&name).map_err(bad)?;
    let mut out = Vec::new();
    f.take(MAX_ENTRY + 1)
        .read_to_end(&mut out)
        .map_err(|e| format!("server archive: {e}"))?;
    if out.len() as u64 > MAX_ENTRY {
        return Err(format!("{entry} is too large"));
    }
    Ok(out)
}

/// Whether the server answers on the NAS (after its start).
pub fn answers(host: &str) -> bool {
    use std::net::ToSocketAddrs;
    let Ok(mut addrs) = (host, PORT).to_socket_addrs() else {
        return false;
    };
    addrs.any(|a| std::net::TcpStream::connect_timeout(&a, Duration::from_secs(3)).is_ok())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mac_and_windows_files() {
        let mac = Found {
            system: System::Mac,
            arch: "arm_64",
            root: true,
            host_key: String::new(),
            data: String::new(),
        };
        assert_eq!(mac.package("0.3.8"), "seamline-server-macos-arm_64");
        assert_eq!(
            archive_entry(&mac.package("0.3.8")).as_deref(),
            Some("macos-arm64/seamline-server")
        );
        let win = Found {
            system: System::Windows,
            ..mac
        };
        assert_eq!(
            archive_entry(&win.package("0.3.8")).as_deref(),
            Some("windows-x64/seamline-server.exe")
        );
        assert_eq!(cmd_quote("Studio \"A\" & B"), "\"Studio A  B\"");
    }

    /// A server archive as the release workflow makes it (top folder, deflate).
    fn archive(files: &[(&str, &[u8])]) -> Vec<u8> {
        use std::io::Write;
        let mut zip = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
        let opts = zip::write::SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Deflated);
        for (name, data) in files {
            zip.start_file(*name, opts).unwrap();
            zip.write_all(data).unwrap();
        }
        zip.finish().unwrap().into_inner()
    }

    #[test]
    fn servers_in_the_bundle_resources() {
        let mac = std::path::Path::new("/Applications/Cleis.app/Contents/MacOS");
        assert_eq!(
            server_dirs(mac),
            [
                mac.join("server"),
                std::path::PathBuf::from("/Applications/Cleis.app/Contents/Resources/server")
            ]
        );
        let win = std::path::Path::new("/opt/cleis");
        assert_eq!(server_dirs(win), [win.join("server")]);
    }

    #[test]
    fn server_archive_is_found_in_the_sums() {
        let sums = "aa11  Cleis-0.2.5-abc1234-windows-x64-setup.exe\n\
                    bb22  Seamline-Server-0.2.5-abc1234.zip\n\
                    cc33  Seamline-Server-0.2.6-abc1234.zip\n";
        let (name, line) = archive_in(sums, "0.2.5").unwrap();
        assert_eq!(name, "Seamline-Server-0.2.5-abc1234.zip");
        assert!(line.starts_with("bb22"));
        assert!(archive_in(sums, "0.2.4").is_none());
        assert!(archive_in("dd44  ../Seamline-Server-0.2.5-x.zip\n", "0.2.5").is_none());
    }

    #[test]
    fn package_names_map_to_the_archive() {
        let q = Found {
            system: System::Qnap,
            arch: "arm_64",
            root: true,
            host_key: String::new(),
            data: String::new(),
        };
        assert_eq!(
            archive_entry(&q.package("0.2.5")).unwrap(),
            "qnap/SeamlineServer_0.2.5_arm_64.qpkg"
        );
        assert_eq!(
            archive_entry("seamline-server-x86_64").unwrap(),
            "linux-x64/seamline-server"
        );
        assert_eq!(
            archive_entry("seamline-server-arm_64").unwrap(),
            "linux-arm64/seamline-server"
        );
        assert!(archive_entry("../seamline-server").is_none());
        assert!(archive_entry("SeamlineServer_../x.qpkg").is_none());
    }

    #[test]
    fn a_file_comes_out_of_the_archive() {
        let zip = archive(&[
            ("Seamline-Server-0.2.5-abc1234/README.md", b"guide"),
            (
                "Seamline-Server-0.2.5-abc1234/linux-x64/seamline-server",
                b"x64 server",
            ),
            (
                "Seamline-Server-0.2.5-abc1234/qnap/SeamlineServer_0.2.5_x86_64.qpkg",
                b"qpkg",
            ),
            (
                "elsewhere/deeper/linux-arm64/seamline-server",
                b"not this one",
            ),
        ]);
        assert_eq!(
            extract(&zip, "linux-x64/seamline-server").unwrap(),
            b"x64 server"
        );
        assert_eq!(
            extract(&zip, "qnap/SeamlineServer_0.2.5_x86_64.qpkg").unwrap(),
            b"qpkg"
        );
        assert!(extract(&zip, "linux-arm64/seamline-server").is_err());
        assert!(extract(b"not a zip", "linux-x64/seamline-server").is_err());
    }

    #[test]
    fn probe_is_read() {
        assert_eq!(
            read_probe("x86_64\n0\nQNAP\n").unwrap(),
            (System::Qnap, "x86_64", true)
        );
        assert_eq!(
            read_probe("aarch64\n1026\nSYSTEMD\n").unwrap(),
            (System::Systemd, "arm_64", false)
        );
        assert_eq!(
            read_probe("x86_64\n1000\n").unwrap(),
            (System::Plain, "x86_64", false)
        );
        assert!(read_probe("armv7l\n0\n").is_err());
    }

    #[test]
    fn names_and_quotes() {
        let f = Found {
            system: System::Qnap,
            arch: "x86_64",
            root: true,
            host_key: String::new(),
            data: String::new(),
        };
        assert_eq!(f.package("0.2.2"), "SeamlineServer_0.2.2_x86_64.qpkg");
        assert_eq!(quote("L'atelier"), r"'L'\''atelier'");
    }

    /// Against a real OpenSSH server on 127.0.0.1 (skipped without one, or without a built
    /// `seamline-server`): the probe, then the "plain" way, which needs neither root nor systemd.
    #[test]
    fn openssh_plain_install() {
        use std::process::{Command, Stdio};
        let skip = |why: &str| {
            assert!(
                std::env::var_os("CLEIS_REQUIRE_ALL").is_none(),
                "not run: {why}"
            );
            eprintln!("skipped: {why}");
        };
        let sshd = std::path::Path::new("/usr/sbin/sshd");
        let Some(server) = crate::host::server_exe() else {
            return skip("seamline-server is not built");
        };
        if !sshd.exists() {
            return skip("no OpenSSH server");
        }
        let dir = tempfile::tempdir().unwrap();
        let d = dir.path();
        for name in ["host", "user"] {
            assert!(
                Command::new("ssh-keygen")
                    .args(["-q", "-t", "ed25519", "-N", "", "-f"])
                    .arg(d.join(name))
                    .status()
                    .unwrap()
                    .success()
            );
        }
        let port = std::net::TcpListener::bind("127.0.0.1:0")
            .unwrap()
            .local_addr()
            .unwrap()
            .port();
        let home = d.join("nas-home");
        let cfg = d.join("sshd.conf");
        std::fs::write(
            &cfg,
            format!(
                "Port {port}\nListenAddress 127.0.0.1\nHostKey {}\nAuthorizedKeysFile {}\nPidFile {}\nStrictModes no\nUsePAM no\nPasswordAuthentication no\nPermitRootLogin yes\nSubsystem sftp internal-sftp\nSetEnv SEAMLINE_SERVER_HOME={}\n",
                d.join("host").display(),
                d.join("user.pub").display(),
                d.join("sshd.pid").display(),
                home.display(),
            ),
        )
        .unwrap();
        let mut child = Command::new(sshd)
            .args(["-D", "-e", "-f"])
            .arg(&cfg)
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        let up = (0..50).any(|_| {
            std::thread::sleep(Duration::from_millis(100));
            std::net::TcpStream::connect(("127.0.0.1", port)).is_ok()
        });
        if !up {
            let _ = child.kill();
            let _ = child.wait();
            return skip("the OpenSSH server did not start");
        }
        let user = String::from_utf8(Command::new("id").arg("-un").output().unwrap().stdout)
            .unwrap()
            .trim()
            .to_owned();
        let nas = Nas {
            host: "127.0.0.1".into(),
            port,
            user,
            secret: Secret {
                token: String::new(),
                key: std::fs::read_to_string(d.join("user")).unwrap(),
                ..Default::default()
            },
        };
        let mut found = probe(&nas).unwrap();
        assert!(found.host_key.starts_with("SHA256:"), "{found:?}");
        assert_eq!(found.arch, "x86_64");
        // This machine may run systemd: the plain way is the one tried here.
        found.system = System::Plain;
        let bin = std::fs::read(server).unwrap();
        let steps = std::cell::RefCell::new(vec![]);
        let code = install(&nas, &found, "L'atelier Example", &bin, None, None, |s| {
            steps.borrow_mut().push(s)
        });
        let pid = std::fs::read_to_string(home.join("pid")).unwrap_or_default();
        if !pid.trim().is_empty() {
            let _ = Command::new("kill").arg(pid.trim()).status();
        }
        child.kill().unwrap();
        child.wait().unwrap();
        let code = code.unwrap();
        assert!(cleis_core::org::Invitation::parse(&code).is_some());
        assert!(home.join("data/server.db").exists());
        assert_eq!(steps.into_inner().len(), 2);
    }
}
