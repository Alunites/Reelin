//! A server of one's own (D-174): WebDAV, as a Synology or QNAP NAS (WebDAV Server package,
//! HTTPS port 5006 by default), Nextcloud or ownCloud serve it. The vault is a file in a folder
//! there, read and written with the account's user and password (HTTP Basic, inside TLS).
//! A NAS usually has a certificate of its own: its SHA-256 is shown at the first connection and
//! pinned once trusted (`seamline_net`, as for an organization's server).

use crate::remote::{RemoteError, Version};
use data_encoding::BASE64;
use seamline_net::{Client, NetError, Trust};

/// `https://host:port/a/b` → (`host:port`, `/a/b`).
pub fn split_url(url: &str) -> Result<(String, String), RemoteError> {
    let rest = url
        .trim()
        .strip_prefix("https://")
        .ok_or_else(|| RemoteError::Other("The address starts with https://".into()))?;
    let (host, path) = match rest.split_once('/') {
        Some((h, p)) => (h.to_owned(), format!("/{}", p.trim_end_matches('/'))),
        None => (rest.to_owned(), String::new()),
    };
    let host = if host.contains(':') && !host.ends_with(']') {
        host
    } else {
        format!("{host}:443")
    };
    if host.starts_with(':') {
        return Err(RemoteError::Other("The address has no server".into()));
    }
    Ok((host, path))
}

/// A path's segments made safe for the request line (spaces, accents…).
fn encode(path: &str) -> String {
    path.split('/')
        .map(|seg| {
            let mut out = String::new();
            for b in seg.bytes() {
                if b.is_ascii_alphanumeric() || b"-._~".contains(&b) {
                    out.push(b as char);
                } else {
                    out.push_str(&format!("%{b:02X}"));
                }
            }
            out
        })
        .collect::<Vec<_>>()
        .join("/")
}

struct Dav {
    client: Client,
    base: String,
    auth: String,
}

impl Dav {
    fn new(url: &str, user: &str, password: &str, cert: &str) -> Result<Self, RemoteError> {
        let (host, base) = split_url(url)?;
        let pin = data_encoding::HEXLOWER_PERMISSIVE
            .decode(cert.as_bytes())
            .ok()
            .and_then(|b| <[u8; 32]>::try_from(b).ok())
            .ok_or_else(|| {
                RemoteError::Other("The server's certificate is not trusted yet".into())
            })?;
        let mut client = Client::new(&host, Trust::Pinned(vec![pin]));
        client.timeout = std::time::Duration::from_secs(60);
        Ok(Dav {
            client,
            base,
            auth: format!(
                "Basic {}",
                BASE64.encode(format!("{user}:{password}").as_bytes())
            ),
        })
    }

    fn path(&self, file: &str) -> String {
        encode(&format!("{}/{}", self.base, file.trim_start_matches('/')))
    }

    fn call(
        &self,
        method: &str,
        path: &str,
        extra: &[(&str, &str)],
        body: Option<&[u8]>,
    ) -> Result<seamline_net::Response, RemoteError> {
        let mut headers = vec![("Authorization", self.auth.as_str())];
        headers.extend_from_slice(extra);
        let r = self
            .client
            .request(method, path, &headers, body)
            .map_err(net_error)?;
        match r.status {
            401 | 403 => Err(RemoteError::Other(
                "The server refused the user or the password".into(),
            )),
            _ => Ok(r),
        }
    }
}

fn net_error(e: NetError) -> RemoteError {
    RemoteError::Other(match e {
        NetError::Unreachable(m) => format!("The server cannot be reached: {m}"),
        other => other.to_string(),
    })
}

/// The SHA-256 of the certificate the server shows (first connection), in hex.
pub fn first_sight(url: &str) -> Result<String, RemoteError> {
    let (host, base) = split_url(url)?;
    let client = Client::new(&host, Trust::FirstSight);
    let r = client
        .request("HEAD", &encode(&format!("{base}/")), &[], None)
        .map_err(net_error)?;
    Ok(data_encoding::HEXLOWER.encode(&r.cert))
}

/// `AB:12:…` of a certificate's hash, as a NAS shows it.
pub fn shown(cert: &str) -> String {
    cert.to_uppercase()
        .as_bytes()
        .chunks(2)
        .map(|c| String::from_utf8_lossy(c).into_owned())
        .collect::<Vec<_>>()
        .join(":")
}

/// The file and its version (its `ETag`); `None` when there is none.
pub fn read(
    url: &str,
    user: &str,
    password: &str,
    cert: &str,
    file: &str,
) -> Result<Option<(String, Vec<u8>)>, RemoteError> {
    let d = Dav::new(url, user, password, cert)?;
    let r = d.call("GET", &d.path(file), &[], None)?;
    match r.status {
        200 => Ok(Some((r.etag.unwrap_or_default(), r.body))),
        404 => Ok(None),
        s => Err(RemoteError::Other(format!("The server answers {s}"))),
    }
}

/// Its version without its bytes.
pub fn version(
    url: &str,
    user: &str,
    password: &str,
    cert: &str,
    file: &str,
) -> Result<Version, RemoteError> {
    let d = Dav::new(url, user, password, cert)?;
    let r = d.call("HEAD", &d.path(file), &[], None)?;
    match r.status {
        200 => Ok(r.etag),
        404 => Ok(None),
        s => Err(RemoteError::Other(format!("The server answers {s}"))),
    }
}

/// Written over what was read (`If-Match`), or made when there was nothing (`If-None-Match`).
pub fn write(
    url: &str,
    user: &str,
    password: &str,
    cert: &str,
    file: &str,
    bytes: &[u8],
    version: Version,
) -> Result<(), RemoteError> {
    let d = Dav::new(url, user, password, cert)?;
    let cond = match &version {
        Some(tag) if !tag.is_empty() => ("If-Match", tag.as_str()),
        Some(_) => ("X-Cleis", "no-etag"),
        None => ("If-None-Match", "*"),
    };
    let put = || {
        d.call(
            "PUT",
            &d.path(file),
            &[("Content-Type", "application/octet-stream"), cond],
            Some(bytes),
        )
    };
    let mut r = put()?;
    // Mockup 69c: a file in a folder not made yet (a shared sync's): its folders, then again.
    if r.status == 409 && file.trim_matches('/').contains('/') {
        let parts: Vec<&str> = file.trim_matches('/').split('/').collect();
        for n in 1..parts.len() {
            let dir = parts[..n].join("/");
            let _ = d.call("MKCOL", &format!("{}/", d.path(&dir)), &[], None)?;
        }
        r = put()?;
    }
    match r.status {
        200 | 201 | 204 => Ok(()),
        412 => Err(RemoteError::Conflict),
        409 => Err(RemoteError::Other(
            "The folder does not exist on the server".into(),
        )),
        s => Err(RemoteError::Other(format!("The server answers {s}"))),
    }
}

pub fn delete(
    url: &str,
    user: &str,
    password: &str,
    cert: &str,
    file: &str,
) -> Result<(), RemoteError> {
    let d = Dav::new(url, user, password, cert)?;
    let r = d.call("DELETE", &d.path(file), &[], None)?;
    match r.status {
        200 | 204 | 404 => Ok(()),
        s => Err(RemoteError::Other(format!("The server answers {s}"))),
    }
}

/// Mockup 69c: the names in the folder `dir` of the place (none when it is not there).
pub fn names(
    url: &str,
    user: &str,
    password: &str,
    cert: &str,
    dir: &str,
) -> Result<Vec<String>, RemoteError> {
    let d = Dav::new(url, user, password, cert)?;
    let path = format!("{}/", d.path(dir).trim_end_matches('/'));
    let r = d.call(
        "PROPFIND",
        &path,
        &[("Depth", "1"), ("Content-Type", "application/xml")],
        Some(b"<?xml version=\"1.0\"?><propfind xmlns=\"DAV:\"><prop><resourcetype/></prop></propfind>"),
    )?;
    match r.status {
        207 | 200 => {}
        404 => return Ok(vec![]),
        s => return Err(RemoteError::Other(format!("The server answers {s}"))),
    }
    Ok(hrefs(&String::from_utf8_lossy(&r.body))
        .into_iter()
        .filter_map(|h| {
            let h = h.trim_end_matches('/');
            // The folder itself is listed first.
            if h.trim_end_matches('/') == path.trim_end_matches('/') {
                return None;
            }
            let last = h.rsplit('/').next()?;
            let name = unpct(last);
            (!name.is_empty()).then_some(name)
        })
        .collect())
}

/// The `href`s of a PROPFIND answer, whatever the prefix of its namespace.
fn hrefs(xml: &str) -> Vec<String> {
    let mut out = vec![];
    let mut rest = xml;
    while let Some(i) = rest.find("href>") {
        let after = &rest[i + 5..];
        // An opening tag: `<d:href>`, `<D:href>` or `<href>`.
        let before = &rest[..i];
        let opening = before
            .rfind('<')
            .is_some_and(|lt| !before[lt..].starts_with("</"));
        let end = after.find('<').unwrap_or(after.len());
        if opening {
            out.push(after[..end].trim().to_owned());
        }
        rest = &after[end..];
    }
    out
}

fn unpct(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = vec![];
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%'
            && i + 2 < b.len()
            && let Ok(v) = u8::from_str_radix(&s[i + 1..i + 3], 16)
        {
            out.push(v);
            i += 3;
        } else {
            out.push(b[i]);
            i += 1;
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// The folder is there and the user may use it.
pub fn check(url: &str, user: &str, password: &str, cert: &str) -> Result<(), RemoteError> {
    let d = Dav::new(url, user, password, cert)?;
    let r = d.call(
        "PROPFIND",
        &format!("{}/", encode(&d.base)),
        &[("Depth", "0"), ("Content-Type", "application/xml")],
        Some(b"<?xml version=\"1.0\"?><propfind xmlns=\"DAV:\"><prop><resourcetype/></prop></propfind>"),
    )?;
    match r.status {
        207 | 200 => Ok(()),
        404 => Err(RemoteError::Other(
            "The folder does not exist on the server".into(),
        )),
        405 => Err(RemoteError::Other(
            "This address does not answer WebDAV (check its port, often 5006 on a Synology)".into(),
        )),
        s => Err(RemoteError::Other(format!("The server answers {s}"))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn listed_names() {
        let xml = r#"<?xml version="1.0"?><d:multistatus xmlns:d="DAV:"><d:response><d:href>/home/Cleis/share/</d:href></d:response><d:response><d:href>/home/Cleis/share/ops~a~1.json</d:href></d:response><d:response><d:href>/home/Cleis/share/cleis%20org.json</d:href></d:response></d:multistatus>"#;
        let h = hrefs(xml);
        assert_eq!(h.len(), 3);
        assert_eq!(unpct("cleis%20org.json"), "cleis org.json");
    }

    #[test]
    fn addresses() {
        assert_eq!(
            split_url("https://nas.example-studio.com:5006/home/Cleis/").unwrap(),
            ("nas.example-studio.com:5006".into(), "/home/Cleis".into())
        );
        assert_eq!(
            split_url("https://cloud.example-studio.com").unwrap(),
            ("cloud.example-studio.com:443".into(), String::new())
        );
        assert!(split_url("http://nas:5005/x").is_err());
        assert_eq!(
            encode("/home/Mes fichiers/vault.cleis"),
            "/home/Mes%20fichiers/vault.cleis"
        );
        assert_eq!(shown("ab12"), "AB:12");
    }
}
