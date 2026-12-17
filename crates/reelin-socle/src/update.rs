//! Updates (D-74): the newest version published on GitHub. On Windows its installer (D-75) is
//! downloaded, checked against its published checksum and started silently with `/UPDATE`: it
//! asks this copy to quit (`--quit`), installs, then starts Cleis again. On a Mac (D-189) its
//! disk image is downloaded and checked, its Reelin.app copied beside this one; once this copy
//! has quit, a small helper puts it in its place and opens it. Downloaded by Cleis itself, it
//! carries no quarantine mark: no "Open Anyway" again. Elsewhere the release page opens.
//! Network and files: call off the interface thread.

use std::time::Duration;

/// Where versions are published (public repository).
const RELEASES: &str = "https://api.github.com/repos/Alunites/Reelin/releases?per_page=30";
/// Looked again after this long while Cleis runs.
pub const EVERY: Duration = Duration::from_secs(6 * 3600);
/// Largest download accepted.
const MAX_BYTES: u64 = 300 * 1024 * 1024;

/// A version newer than the running one.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Release {
    /// `0.2.1`, without the `v`.
    pub version: String,
    pub prerelease: bool,
    /// The release's page.
    pub page: String,
    /// The package for this computer, when one is published.
    pub package: Option<Package>,
}

/// A version's file for this computer.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Package {
    pub name: String,
    pub url: String,
    /// Its checksum: `<name>.sha256` when published (Windows), else the version's SHA256SUMS.
    pub sums: String,
}

/// The running version.
pub fn current() -> &'static str {
    env!("CARGO_PKG_VERSION")
}

/// The end of the package name for this computer (`None`: Cleis cannot replace itself here,
/// the release page opens instead).
fn package_suffix() -> Option<&'static str> {
    if cfg!(all(windows, target_arch = "x86_64")) {
        Some("-windows-x64.exe")
    } else if cfg!(all(target_os = "macos", target_arch = "aarch64")) {
        Some("-macos-apple-silicon.dmg")
    } else if cfg!(all(target_os = "macos", target_arch = "x86_64")) {
        Some("-macos-intel.dmg")
    } else {
        None
    }
}

static LATEST: std::sync::Mutex<Option<String>> = std::sync::Mutex::new(None);

/// The newer version GitHub has, as the app's own check last found (mockup 60a).
pub fn set_latest(v: Option<String>) {
    if let Ok(mut l) = LATEST.lock() {
        *l = v;
    }
}

pub fn latest_seen() -> Option<String> {
    LATEST.lock().ok().and_then(|l| l.clone())
}

/// Whether `a` is a newer version than `b` (mockup 60a: the server's).
pub fn newer(a: &str, b: &str) -> bool {
    matches!((parse(a), parse(b)), (Some(x), Some(y)) if x > y)
}

/// `0.2.1-beta.1` → comparable; `None` if it is not a version.
fn parse(v: &str) -> Option<semver::Version> {
    semver::Version::parse(v.trim().trim_start_matches('v')).ok()
}

/// The newest version above `current` in GitHub's answer (`releases`: its JSON list). Drafts
/// never count; pre-releases only with `pre`.
pub fn pick(
    releases: &serde_json::Value,
    current: &str,
    pre: bool,
    suffix: Option<&str>,
) -> Option<Release> {
    let now = parse(current)?;
    releases
        .as_array()?
        .iter()
        .filter(|r| !r["draft"].as_bool().unwrap_or(true))
        .filter(|r| pre || !r["prerelease"].as_bool().unwrap_or(false))
        .filter_map(|r| {
            let tag = r["tag_name"].as_str()?;
            let v = parse(tag)?;
            (v > now).then_some((v, r))
        })
        .max_by(|a, b| a.0.cmp(&b.0))
        .map(|(v, r)| {
            let assets = r["assets"].as_array().cloned().unwrap_or_default();
            let url_of = |name: &str| {
                assets
                    .iter()
                    .find(|a| a["name"].as_str() == Some(name))
                    .and_then(|a| a["browser_download_url"].as_str())
                    .map(str::to_owned)
            };
            let package = suffix.and_then(|suffix| {
                let name = assets
                    .iter()
                    .filter_map(|a| a["name"].as_str())
                    .find(|n| n.starts_with(&format!("Reelin-{v}-")) && n.ends_with(suffix))?;
                Some(Package {
                    name: name.to_owned(),
                    url: url_of(name)?,
                    sums: url_of(&format!("{name}.sha256")).or_else(|| url_of("SHA256SUMS"))?,
                })
            });
            Release {
                version: v.to_string(),
                prerelease: r["prerelease"].as_bool().unwrap_or(false),
                page: r["html_url"].as_str().unwrap_or_default().to_owned(),
                package,
            }
        })
}

/// 10/12/2026: a slow connection goes on (a 60 MB disk image at a few hundred KB/s took more than
/// the 300 s once allowed for everything); a connection that stops answering fails.
fn agent() -> ureq::Agent {
    ureq::Agent::config_builder()
        .timeout_connect(Some(Duration::from_secs(30)))
        .timeout_recv_response(Some(Duration::from_secs(60)))
        .timeout_per_read(Some(Duration::from_secs(60)))
        .timeout_global(Some(Duration::from_secs(3600)))
        .user_agent(concat!("Reelin/", env!("CARGO_PKG_VERSION")))
        .build()
        .new_agent()
}

/// Asks GitHub for the newest version (network).
pub fn check(pre: bool) -> Result<Option<Release>, String> {
    let list: serde_json::Value = agent()
        .get(RELEASES)
        .header("Accept", "application/vnd.github+json")
        .call()
        .map_err(|e| format!("GitHub: {e}"))?
        .body_mut()
        .read_json()
        .map_err(|e| format!("GitHub: {e}"))?;
    Ok(pick(&list, current(), pre, package_suffix()))
}

/// Versions de Seamline, pour la vérification du serveur (pré-versions comprises).
const SEAMLINE_RELEASES: &str =
    "https://api.github.com/repos/matv-studio/Seamline/releases?per_page=30";

/// Essais et démonstration : les versions de Seamline comme GitHub les donnerait (jamais le
/// réseau).
pub static SEAMLINE_STAND_IN: std::sync::Mutex<Option<serde_json::Value>> =
    std::sync::Mutex::new(None);

/// Le Seamline le plus récent au-dessus de `server` (pré-versions comprises, jamais un
/// brouillon ni une version sans l'archive du serveur et ses `SHA256SUMS`).
pub fn check_server(server: &str) -> Result<Option<String>, String> {
    let stand_in = SEAMLINE_STAND_IN.lock().ok().and_then(|s| s.clone());
    let list = match stand_in {
        Some(l) => l,
        None => agent()
            .get(SEAMLINE_RELEASES)
            .header("Accept", "application/vnd.github+json")
            .call()
            .map_err(|e| format!("GitHub: {e}"))?
            .body_mut()
            .read_json()
            .map_err(|e| format!("GitHub: {e}"))?,
    };
    let complete: Vec<serde_json::Value> = list
        .as_array()
        .map(|a| {
            a.iter()
                .filter(|r| {
                    let names: Vec<&str> = r["assets"]
                        .as_array()
                        .map(|x| x.iter().filter_map(|a| a["name"].as_str()).collect())
                        .unwrap_or_default();
                    names.contains(&"SHA256SUMS")
                        && names
                            .iter()
                            .any(|n| n.starts_with("Seamline-Server-") && n.ends_with(".zip"))
                })
                .cloned()
                .collect()
        })
        .unwrap_or_default();
    Ok(pick(&serde_json::Value::Array(complete), server, true, None).map(|r| r.version))
}

pub(crate) fn download(url: &str) -> Result<Vec<u8>, String> {
    agent()
        .get(url)
        .call()
        .map_err(|e| format!("download: {e}"))?
        .body_mut()
        .with_config()
        .limit(MAX_BYTES)
        .read_to_vec()
        .map_err(|e| format!("download: {e}"))
}

/// Checks the package against its published checksum: `<hex>  <name>` lines, the one of `name`
/// (or the first, a `.sha256` file holding one).
pub fn verify(package: &[u8], sums: &str, name: &str) -> Result<(), String> {
    let lines: Vec<Vec<&str>> = sums
        .lines()
        .map(|l| l.split_whitespace().collect::<Vec<_>>())
        .filter(|w| !w.is_empty())
        .collect();
    let want = lines
        .iter()
        .find(|w| w.get(1).is_some_and(|n| n.trim_start_matches('*') == name))
        .or(lines.first().filter(|_| lines.len() == 1))
        .map(|w| w[0].to_ascii_lowercase())
        .ok_or("no checksum for this file")?;
    let got: String = seamline_crypto::sha256(package)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    if got == want {
        Ok(())
    } else {
        Err("the download does not match its checksum".into())
    }
}

/// Downloads and checks the package, then puts it to work (network and files); the caller then
/// quits: on Windows the installer waits for it, on a Mac the helper does.
pub fn install(r: &Release) -> Result<(), String> {
    let p = r.package.as_ref().ok_or("no package for this computer")?;
    let data = download(&p.url)?;
    let sums = String::from_utf8(download(&p.sums)?).map_err(|e| e.to_string())?;
    verify(&data, &sums, &p.name)?;
    if cfg!(target_os = "macos") {
        return replace_app(&data, &r.version);
    }
    replace_exe(&data, &r.version)
}

/// Reelin pour Windows est un seul programme : le nouveau est écrit à côté, puis un petit script
/// attend que celui-ci se ferme, le remplace et relance Reelin.
fn replace_exe(data: &[u8], version: &str) -> Result<(), String> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let dir = exe.parent().ok_or("no folder above reelin.exe")?;
    let staged = dir.join(format!(".reelin-{version}.exe"));
    std::fs::write(&staged, data).map_err(|e| format!("{}: {e}", staged.display()))?;
    let script = std::env::temp_dir().join(format!("reelin-update-{version}.cmd"));
    let q = |p: &std::path::Path| format!("\"{}\"", p.display());
    let body = format!(
        "@echo off\r\n:wait\r\ntasklist /FI \"PID eq {pid}\" | find \"{pid}\" >nul && (timeout /t 1 /nobreak >nul & goto wait)\r\nmove /Y {new} {exe} >nul\r\nstart \"\" {exe}\r\ndel \"%~f0\"\r\n",
        pid = std::process::id(),
        new = q(&staged),
        exe = q(&exe),
    );
    std::fs::write(&script, body).map_err(|e| format!("{}: {e}", script.display()))?;
    std::process::Command::new("cmd")
        .args(["/C", &script.display().to_string()])
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
        .map(|_| ())
        .map_err(|e| format!("cmd: {e}"))
}

/// The `.app` folder this program runs from (`…/Reelin.app/Contents/MacOS/Cleis`).
fn running_bundle() -> Option<std::path::PathBuf> {
    let exe = std::env::current_exe().ok()?;
    exe.ancestors()
        .find(|p| p.extension().is_some_and(|e| e == "app"))
        .map(|p| p.to_path_buf())
}

fn run(cmd: &str, args: &[&std::ffi::OsStr]) -> Result<(), String> {
    let out = std::process::Command::new(cmd)
        .args(args)
        .output()
        .map_err(|e| format!("{cmd}: {e}"))?;
    if out.status.success() {
        Ok(())
    } else {
        Err(format!(
            "{cmd}: {}",
            String::from_utf8_lossy(&out.stderr).trim()
        ))
    }
}

/// D-189: the disk image's Reelin.app copied beside the running one (same volume, its signature
/// kept by `ditto`) and checked; a helper waits for this copy to quit, swaps the two and opens
/// the new one. A Reelin.app the user cannot write to (installed by another account): the error
/// says so, and the release page stays the way.
fn replace_app(dmg: &[u8], version: &str) -> Result<(), String> {
    use std::ffi::OsStr;
    let bundle = running_bundle().ok_or("Reelin does not run from a Reelin.app")?;
    let parent = bundle.parent().ok_or("no folder above Reelin.app")?;
    let staged = parent.join(format!(".Reelin-{version}.app"));
    let work = std::env::temp_dir().join(format!("reelin-update-{version}"));
    let _ = std::fs::remove_dir_all(&work);
    std::fs::create_dir_all(&work).map_err(|e| format!("{}: {e}", work.display()))?;
    let image = work.join("Reelin.dmg");
    let mount = work.join("mount");
    std::fs::write(&image, dmg).map_err(|e| format!("{}: {e}", image.display()))?;
    std::fs::create_dir_all(&mount).map_err(|e| format!("{}: {e}", mount.display()))?;
    run(
        "hdiutil",
        &[
            OsStr::new("attach"),
            OsStr::new("-nobrowse"),
            OsStr::new("-readonly"),
            OsStr::new("-noautoopen"),
            OsStr::new("-mountpoint"),
            mount.as_os_str(),
            image.as_os_str(),
        ],
    )?;
    let _ = std::fs::remove_dir_all(&staged);
    let copied = run(
        "ditto",
        &[mount.join("Reelin.app").as_os_str(), staged.as_os_str()],
    );
    let _ = run(
        "hdiutil",
        &[
            OsStr::new("detach"),
            OsStr::new("-force"),
            mount.as_os_str(),
        ],
    );
    copied?;
    if let Err(e) = run(
        "codesign",
        &[
            OsStr::new("--verify"),
            OsStr::new("--strict"),
            staged.as_os_str(),
        ],
    ) {
        let _ = std::fs::remove_dir_all(&staged);
        return Err(e);
    }
    let _ = std::fs::remove_dir_all(&work);
    // The helper: once this copy is gone, the old app aside, the new one in its place, opened;
    // the old one deleted only then (kept if the swap fails).
    let q = |p: &std::path::Path| format!("'{}'", p.display().to_string().replace('\'', "'\\''"));
    let old = parent.join(format!(".Reelin-old-{}.app", std::process::id()));
    let script = format!(
        "while kill -0 {pid} 2>/dev/null; do sleep 0.2; done; \
         mv {app} {old} && mv {new} {app} && rm -rf {old}; open {app}",
        pid = std::process::id(),
        app = q(&bundle),
        old = q(&old),
        new = q(&staged),
    );
    std::process::Command::new("/bin/sh")
        .args(["-c", &script])
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
        .map(|_| ())
        .map_err(|e| format!("sh: {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn rel(tag: &str, pre: bool, draft: bool) -> serde_json::Value {
        let v = tag.trim_start_matches('v');
        json!({
            "tag_name": tag, "prerelease": pre, "draft": draft,
            "html_url": format!("https://github.com/Alunites/Reelin/releases/tag/{tag}"),
            "assets": [
                {"name": format!("Reelin-{v}-abc1234-windows-x64.exe"),
                 "browser_download_url": format!("https://example-dl.com/{v}.exe")},
                {"name": format!("Reelin-{v}-abc1234-windows-x64.exe.sha256"),
                 "browser_download_url": format!("https://example-dl.com/{v}.exe.sha256")},
            ]
        })
    }

    #[test]
    fn picks_the_newest_allowed_version() {
        let list = json!([
            rel("v0.2.0", true, false),
            rel("v0.3.0", true, false),
            rel("v0.2.5", false, false),
            rel("v0.4.0", false, true),
        ]);
        let suffix = Some("-windows-x64.exe");
        let r = pick(&list, "0.2.0", true, suffix).unwrap();
        assert_eq!(r.version, "0.3.0");
        assert!(r.prerelease);
        assert_eq!(
            r.package,
            Some(Package {
                name: "Reelin-0.3.0-abc1234-windows-x64.exe".into(),
                url: "https://example-dl.com/0.3.0.exe".into(),
                sums: "https://example-dl.com/0.3.0.exe.sha256".into(),
            })
        );
        // Without pre-releases: the stable one; the draft never.
        assert_eq!(
            pick(&list, "0.2.0", false, suffix).unwrap().version,
            "0.2.5"
        );
        assert_eq!(pick(&list, "0.3.0", true, suffix), None);
        // No package for this computer: the page only.
        assert_eq!(pick(&list, "0.2.0", true, None).unwrap().package, None);
    }

    #[test]
    fn a_mac_package_takes_the_versions_sums() {
        let list = json!([{
            "tag_name": "v0.4.0", "prerelease": false, "draft": false, "html_url": "p",
            "assets": [
                {"name": "Reelin-0.4.0-abc1234-macos-intel.dmg", "browser_download_url": "i"},
                {"name": "Reelin-0.4.0-abc1234-macos-apple-silicon.dmg", "browser_download_url": "a"},
                {"name": "SHA256SUMS", "browser_download_url": "s"},
            ]
        }]);
        let r = pick(&list, "0.3.5", false, Some("-macos-apple-silicon.dmg")).unwrap();
        assert_eq!(
            r.package,
            Some(Package {
                name: "Reelin-0.4.0-abc1234-macos-apple-silicon.dmg".into(),
                url: "a".into(),
                sums: "s".into(),
            })
        );
    }

    #[test]
    fn checks_the_package() {
        let data = b"package";
        let hex: String = seamline_crypto::sha256(data)
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect();
        assert!(verify(data, &format!("{}  x.zip\r\n", hex.to_uppercase()), "x.zip").is_ok());
        assert!(verify(b"other", &format!("{hex}  x.zip"), "x.zip").is_err());
        // D-189: a Mac disk image is checked against its line of the version's SHA256SUMS.
        let sums = format!("{}  a.dmg\n{hex}  b.dmg\n", "0".repeat(64));
        assert!(verify(data, &sums, "b.dmg").is_ok());
        assert!(verify(data, &sums, "a.dmg").is_err());
        assert!(verify(data, &sums, "c.dmg").is_err());
    }
}
