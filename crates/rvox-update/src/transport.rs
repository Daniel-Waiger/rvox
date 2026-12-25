//! Where the release list and the download come from.
//!
//! [`Transport`] is the one interface. [`HttpsTransport`] is the real network,
//! [`FileTransport`] reads a feed from a folder of this computer (for tests and tours).

use crate::feed::{CHANGES_ASSET, RELEASES_URL};
use crate::version::Version;
use rvox_core::{CancelToken, Error, Progress, Result};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

/// The only hosts the program talks to for an update.
pub const ALLOWED_HOSTS: [&str; 4] = ["api.github.com", "github.com", "objects.githubusercontent.com", "release-assets.githubusercontent.com"];
/// Longest wait for a connection.
pub const CONNECT_TIMEOUT: Duration = Duration::from_secs(5);
/// Longest wait for the whole list of releases.
pub const LIST_TIMEOUT: Duration = Duration::from_secs(15);
/// Longest silence during the download.
const READ_TIMEOUT: Duration = Duration::from_secs(30);
/// Most redirects that are followed.
const MAX_REDIRECTS: usize = 5;

/// Fetches texts and files.
pub trait Transport: Send + Sync {
    /// Get a small text (the list of releases, `changes.json`). More than `max_bytes` is
    /// an error.
    fn get_text(&self, url: &str, max_bytes: u64, cancel: &CancelToken) -> Result<String>;
    /// Write what is behind `url` to the new file `dest`. More than `max_bytes` is an
    /// error. `progress.done` follows the bytes that arrived.
    fn download(&self, url: &str, dest: &Path, max_bytes: u64, progress: &Progress, cancel: &CancelToken) -> Result<()>;
}

/// Copy `from` to `to` in blocks. Stops at more than `max_bytes`, and when cancelled.
fn copy_limited(from: &mut dyn Read, to: &mut dyn Write, max_bytes: u64, progress: Option<&Progress>, cancel: &CancelToken, what: &str) -> Result<u64> {
    let mut block = vec![0u8; 64 * 1024];
    let mut done = 0u64;
    loop {
        cancel.check()?;
        let n = match from.read(&mut block) {
            Ok(0) => return Ok(done),
            Ok(n) => n,
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(e) => return Err(Error::other(format!("{what} stopped before the end: {e}"))),
        };
        done += n as u64;
        if done > max_bytes {
            return Err(Error::other(format!("{what} is larger than the {max_bytes} bytes that are expected")));
        }
        to.write_all(&block[..n]).map_err(|e| Error::other(format!("{what} could not be written: {e}")))?;
        if let Some(p) = progress {
            p.set_done(done);
        }
    }
}

fn text_limited(from: &mut dyn Read, max_bytes: u64, cancel: &CancelToken, what: &str) -> Result<String> {
    let mut bytes = Vec::new();
    copy_limited(from, &mut bytes, max_bytes, None, cancel, what)?;
    String::from_utf8(bytes).map_err(|_| Error::other(format!("{what} is not text")))
}

fn copy_to_new_file(from: &mut dyn Read, dest: &Path, max_bytes: u64, progress: &Progress, cancel: &CancelToken) -> Result<()> {
    let mut file = std::fs::File::options().write(true).create_new(true).open(dest).map_err(|e| Error::io(dest, e))?;
    let r = copy_limited(from, &mut file, max_bytes, Some(progress), cancel, "the download").and_then(|_| file.sync_all().map_err(|e| Error::io(dest, e)));
    drop(file);
    if r.is_err() {
        let _ = std::fs::remove_file(dest);
    }
    r
}

// ------------------------------------------------------------------- network

/// Check that `url` is `https` on one of [`ALLOWED_HOSTS`]. `loopback` also allows
/// `http://127.0.0.1` and is only ever true in the tests of this crate.
fn check_url(url: &str, loopback: bool) -> Result<String> {
    let refuse = || Error::other(format!("the address {url:?} is not an allowed download address"));
    let uri: ureq::http::Uri = url.parse().map_err(|_| refuse())?;
    let (Some(scheme), Some(authority), Some(host)) = (uri.scheme_str(), uri.authority(), uri.host()) else { return Err(refuse()) };
    // "user@host" could hide which host is meant.
    if authority.as_str().contains('@') {
        return Err(refuse());
    }
    let host = host.to_ascii_lowercase();
    if loopback && scheme == "http" && host == "127.0.0.1" {
        return Ok(host);
    }
    if scheme != "https" || uri.port_u16().is_some_and(|p| p != 443) || !ALLOWED_HOSTS.contains(&host.as_str()) {
        return Err(refuse());
    }
    Ok(host)
}

/// The address that a redirect names, seen from the address that answered.
fn redirect_target(from: &str, location: &str) -> Result<String> {
    if location.contains("://") {
        return Ok(location.to_string());
    }
    let uri: ureq::http::Uri = from.parse().map_err(|_| Error::other(format!("bad address {from:?}")))?;
    let (Some(scheme), Some(authority)) = (uri.scheme_str(), uri.authority()) else { return Err(Error::other(format!("bad address {from:?}"))) };
    if location.starts_with("//") {
        Ok(format!("{scheme}:{location}"))
    } else if location.starts_with('/') {
        Ok(format!("{scheme}://{authority}{location}"))
    } else {
        Err(Error::other(format!("the server sent an address that is not understood: {location:?}")))
    }
}

/// A network error in words a user can act on.
fn plain(host: &str, e: &ureq::Error) -> Error {
    let text = match e {
        ureq::Error::HostNotFound => format!("the name {host} was not found. Check the network connection."),
        ureq::Error::Timeout(_) => format!("{host} did not answer in time. Check the network connection."),
        ureq::Error::ConnectionFailed => format!("no connection to {host}. Check the network connection."),
        ureq::Error::ConnectProxyFailed(m) => format!("the proxy refused the connection to {host}: {m}"),
        ureq::Error::Rustls(_) | ureq::Error::Tls(_) => secure_failed(host, e),
        ureq::Error::Io(io) if io.to_string().contains("certificate") => secure_failed(host, e),
        other => format!("the connection to {host} failed: {other}"),
    };
    Error::other(text)
}

fn secure_failed(host: &str, e: &ureq::Error) -> String {
    format!("the secure connection to {host} failed: {e}. If your network inspects secure traffic, its certificate must be installed in Windows.")
}

/// HTTPS with the certificate store of the operating system, so that certificates that an
/// administrator added to Windows are accepted. The proxy is taken from `HTTPS_PROXY`, or
/// from the Internet settings of Windows. Nothing about the user or the computer is sent:
/// the only extra line of a request is the name and version of the program.
pub struct HttpsTransport {
    list: ureq::Agent,
    file: ureq::Agent,
    loopback: bool,
}

impl HttpsTransport {
    pub fn new(program_version: &str) -> HttpsTransport {
        Self::build(program_version, false, ureq::Proxy::try_from_env())
    }

    /// Also allows plain `http` to `127.0.0.1`, for the tests of this crate. Release code
    /// cannot reach this function.
    #[cfg(test)]
    fn for_tests(program_version: &str) -> HttpsTransport {
        Self::build(program_version, true, None)
    }

    fn build(program_version: &str, loopback: bool, proxy: Option<ureq::Proxy>) -> HttpsTransport {
        // rustls marks its "ring" backend as old because it has no post-quantum key
        // exchange. The other backend needs more build tools on Windows. What is fetched
        // here is public, so "ring" is enough.
        #[allow(deprecated)]
        let crypto = Arc::new(rustls::crypto::ring::default_provider());
        let agent = |whole: Option<Duration>| -> ureq::Agent {
            let tls = ureq::tls::TlsConfig::builder()
                .provider(ureq::tls::TlsProvider::Rustls)
                .root_certs(ureq::tls::RootCerts::PlatformVerifier)
                .unversioned_rustls_crypto_provider(crypto.clone())
                .build();
            ureq::Agent::config_builder()
                .tls_config(tls)
                .proxy(proxy.clone())
                .https_only(!loopback)
                // Redirects are followed here, one by one, so that each address is checked.
                .max_redirects(0)
                .max_redirects_will_error(false)
                .http_status_as_error(false)
                .user_agent(format!("rvox/{program_version}"))
                .timeout_resolve(Some(CONNECT_TIMEOUT))
                .timeout_connect(Some(CONNECT_TIMEOUT))
                .timeout_recv_response(Some(LIST_TIMEOUT))
                .timeout_per_read(Some(READ_TIMEOUT))
                .timeout_global(whole)
                .build()
                .new_agent()
        };
        HttpsTransport { list: agent(Some(LIST_TIMEOUT)), file: agent(None), loopback }
    }

    /// Ask for `url`, follow allowed redirects, and give the body of the answer.
    fn fetch(&self, agent: &ureq::Agent, url: &str, accept: &str, cancel: &CancelToken) -> Result<ureq::Body> {
        let mut url = url.to_string();
        for _ in 0..=MAX_REDIRECTS {
            cancel.check()?;
            let host = check_url(&url, self.loopback)?;
            let response = agent.get(&url).header("Accept", accept).call().map_err(|e| plain(&host, &e))?;
            match response.status().as_u16() {
                200 => return Ok(response.into_body()),
                301 | 302 | 303 | 307 | 308 => {
                    let location = response.headers().get("location").and_then(|v| v.to_str().ok()).ok_or_else(|| Error::other(format!("{host} sent a redirect without an address")))?;
                    url = redirect_target(&url, location)?;
                }
                code @ (403 | 429) => {
                    return Err(Error::other(format!("{host} refused the request (code {code}). Too many requests can come from one network. Try again in an hour.")));
                }
                404 => return Err(Error::other(format!("{host} has nothing at this address (code 404)"))),
                code => return Err(Error::other(format!("{host} answered with code {code}"))),
            }
        }
        Err(Error::other("the server sent too many redirects"))
    }
}

impl Transport for HttpsTransport {
    fn get_text(&self, url: &str, max_bytes: u64, cancel: &CancelToken) -> Result<String> {
        let body = self.fetch(&self.list, url, "application/vnd.github+json, application/json, */*", cancel)?;
        text_limited(&mut body.into_reader(), max_bytes, cancel, "the answer of the server")
    }

    fn download(&self, url: &str, dest: &Path, max_bytes: u64, progress: &Progress, cancel: &CancelToken) -> Result<()> {
        let body = self.fetch(&self.file, url, "application/octet-stream", cancel)?;
        copy_to_new_file(&mut body.into_reader(), dest, max_bytes, progress, cancel)
    }
}

// --------------------------------------------------------------- local files

/// A feed from a file of this computer (`RVOX_UPDATE_FEED`), for tests and tours.
///
/// The addresses inside the feed are **not** used as paths. The list of releases is the
/// feed file itself. A bulletins file or a download must lie in the same folder as the feed
/// file and have the fixed name (`changes.json`, `rvox-<version>-windows-x64.zip`). The
/// size and the SHA-256 of the feed are checked as for a download from the network.
pub struct FileTransport {
    feed: PathBuf,
}

impl FileTransport {
    pub fn new(feed: impl Into<PathBuf>) -> FileTransport {
        FileTransport { feed: feed.into() }
    }

    /// The file of this computer that stands for `url`.
    fn file_for(&self, url: &str) -> Result<PathBuf> {
        if url == RELEASES_URL {
            return Ok(self.feed.clone());
        }
        let name = url.rsplit('/').next().unwrap_or("");
        let is_zip = name
            .strip_prefix("rvox-")
            .and_then(|r| r.strip_suffix(".zip"))
            .and_then(|r| r.strip_suffix(crate::feed::PLATFORM))
            .and_then(|r| r.strip_suffix('-'))
            .is_some_and(|v| Version::parse(v).is_some() && !v.starts_with('v'));
        if name != CHANGES_ASSET && !is_zip {
            return Err(Error::other(format!("the local feed cannot give {name:?}")));
        }
        Ok(self.feed.parent().unwrap_or(Path::new(".")).join(name))
    }

    fn open(&self, url: &str) -> Result<std::fs::File> {
        let path = self.file_for(url)?;
        std::fs::File::open(&path).map_err(|e| Error::io(&path, e))
    }
}

impl Transport for FileTransport {
    fn get_text(&self, url: &str, max_bytes: u64, cancel: &CancelToken) -> Result<String> {
        text_limited(&mut self.open(url)?, max_bytes, cancel, "the local feed file")
    }

    fn download(&self, url: &str, dest: &Path, max_bytes: u64, progress: &Progress, cancel: &CancelToken) -> Result<()> {
        copy_to_new_file(&mut self.open(url)?, dest, max_bytes, progress, cancel)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{BufRead, BufReader};
    use std::net::TcpListener;
    use std::sync::Mutex;

    /// A small web server on 127.0.0.1. `answer` gives the whole answer for a path. It
    /// serves `requests` requests and then stops. Returns the base address and a record of
    /// the request lines.
    fn serve(requests: usize, answer: impl Fn(&str) -> Vec<u8> + Send + 'static) -> (String, Arc<Mutex<Vec<String>>>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());
        let seen = Arc::new(Mutex::new(Vec::new()));
        let record = seen.clone();
        std::thread::spawn(move || {
            for stream in listener.incoming().take(requests) {
                let mut stream = stream.unwrap();
                let mut reader = BufReader::new(stream.try_clone().unwrap());
                let mut path = String::new();
                loop {
                    let mut line = String::new();
                    if reader.read_line(&mut line).unwrap_or(0) == 0 || line == "\r\n" {
                        break;
                    }
                    if path.is_empty() {
                        path = line.split_whitespace().nth(1).unwrap_or("").to_string();
                    }
                    record.lock().unwrap().push(line.trim_end().to_string());
                }
                let _ = stream.write_all(&answer(&path));
                let _ = stream.flush();
            }
        });
        (base, seen)
    }

    fn ok(body: &[u8]) -> Vec<u8> {
        let mut v = format!("HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", body.len()).into_bytes();
        v.extend_from_slice(body);
        v
    }

    fn status(line: &str, extra: &str) -> Vec<u8> {
        format!("HTTP/1.1 {line}\r\n{extra}Content-Length: 0\r\nConnection: close\r\n\r\n").into_bytes()
    }

    #[test]
    fn only_https_on_the_allowed_hosts() {
        for good in ["https://api.github.com/repos/x", "https://github.com/a/b.zip", "https://GitHub.com:443/a", "https://objects.githubusercontent.com/x?y=1", "https://release-assets.githubusercontent.com/x"] {
            assert!(check_url(good, false).is_ok(), "{good}");
        }
        for bad in [
            "http://github.com/a",
            "https://example.com/a",
            "https://github.com.example.com/a",
            "https://github.com@example.com/a",
            "https://user@github.com/a",
            "https://github.com:8443/a",
            "ftp://github.com/a",
            "file:///etc/passwd",
            "http://127.0.0.1:1/a",
            "/relative",
            "",
        ] {
            assert!(check_url(bad, false).is_err(), "{bad}");
        }
        assert!(check_url("http://127.0.0.1:1/a", true).is_ok());
        assert!(check_url("http://localhost/a", true).is_err());
        // The constructor of release code does not allow the local address.
        let real = HttpsTransport::new("0.0.0");
        let err = real.get_text("http://127.0.0.1:9/x", 10, &CancelToken::new()).unwrap_err().to_string();
        assert!(err.contains("not an allowed"), "{err}");
    }

    #[test]
    fn redirect_addresses() {
        let from = "https://github.com/a/b";
        assert_eq!(redirect_target(from, "https://x/y").unwrap(), "https://x/y");
        assert_eq!(redirect_target(from, "//x/y").unwrap(), "https://x/y");
        assert_eq!(redirect_target(from, "/c").unwrap(), "https://github.com/c");
        assert!(redirect_target(from, "c").is_err());
    }

    #[test]
    fn a_real_request_and_download() {
        let (base, seen) = serve(4, |path| match path {
            "/list" => ok(b"[1, 2]"),
            "/moved" => status("302 Found", "Location: /file\r\n"),
            "/file" => ok(&[7u8; 200_000]),
            _ => status("404 Not Found", ""),
        });
        let t = HttpsTransport::for_tests("9.9.9");
        let cancel = CancelToken::new();
        assert_eq!(t.get_text(&format!("{base}/list"), 100, &cancel).unwrap(), "[1, 2]");
        let dir = tempfile::tempdir().unwrap();
        let dest = dir.path().join("d.zip");
        let progress = Progress::new(200_000);
        t.download(&format!("{base}/moved"), &dest, 200_000, &progress, &cancel).unwrap();
        assert_eq!(std::fs::read(&dest).unwrap(), vec![7u8; 200_000]);
        assert_eq!(progress.done(), 200_000);
        let err = t.get_text(&format!("{base}/nothing"), 100, &cancel).unwrap_err().to_string();
        assert!(err.contains("404"), "{err}");
        let lines = seen.lock().unwrap().join("\n").to_ascii_lowercase();
        assert!(lines.contains("user-agent: rvox/9.9.9"), "{lines}");
        for private in ["cookie", "authorization", "from:", "referer"] {
            assert!(!lines.contains(private), "{private} in {lines}");
        }
    }

    #[test]
    fn refusals_of_the_server_and_limits() {
        let (base, _) = serve(5, |path| match path {
            "/big" => ok(&[b'x'; 1000]),
            "/away" => status("302 Found", "Location: http://example.com/x\r\n"),
            "/loop" => status("302 Found", "Location: /loop\r\n"),
            "/limit" => status("403 Forbidden", ""),
            "/cut" => b"HTTP/1.1 200 OK\r\nContent-Length: 1000\r\nConnection: close\r\n\r\nshort".to_vec(),
            _ => status("500 Oops", ""),
        });
        let t = HttpsTransport::for_tests("1.0.0");
        let cancel = CancelToken::new();
        let text = |p: &str, max| t.get_text(&format!("{base}{p}"), max, &cancel).unwrap_err().to_string();
        assert!(text("/big", 999).contains("larger"));
        assert!(text("/away", 10).contains("not an allowed"));
        assert!(text("/limit", 10).contains("Too many requests"));
        let dir = tempfile::tempdir().unwrap();
        let dest = dir.path().join("d");
        let cut = t.download(&format!("{base}/cut"), &dest, 1000, &Progress::new(1000), &cancel).unwrap_err().to_string();
        assert!(cut.contains("before the end"), "{cut}");
        assert!(!dest.exists(), "a partial file is removed");
        assert!(text("/other", 10).contains("500"));
    }

    #[test]
    fn too_many_redirects_and_cancel() {
        let (base, _) = serve(MAX_REDIRECTS + 1, |_| status("302 Found", "Location: /loop\r\n"));
        let t = HttpsTransport::for_tests("1.0.0");
        let e = t.get_text(&format!("{base}/loop"), 10, &CancelToken::new()).unwrap_err().to_string();
        assert!(e.contains("too many redirects"), "{e}");
        let cancel = CancelToken::new();
        cancel.cancel();
        assert!(matches!(t.get_text(&format!("{base}/loop"), 10, &cancel), Err(Error::Cancelled)));
    }

    #[test]
    fn no_server_gives_a_plain_message() {
        let port = TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
        let t = HttpsTransport::for_tests("1.0.0");
        let e = t.get_text(&format!("http://127.0.0.1:{port}/x"), 10, &CancelToken::new()).unwrap_err().to_string();
        assert!(e.contains("127.0.0.1"), "{e}");
    }

    #[test]
    fn local_feed_uses_only_fixed_names_beside_the_feed() {
        let dir = tempfile::tempdir().unwrap();
        let feed = dir.path().join("feed.json");
        std::fs::write(&feed, "[]").unwrap();
        std::fs::write(dir.path().join("rvox-1.2.3-windows-x64.zip"), b"zip").unwrap();
        let t = FileTransport::new(&feed);
        let c = CancelToken::new();
        assert_eq!(t.get_text(RELEASES_URL, 100, &c).unwrap(), "[]");
        assert!(t.get_text(RELEASES_URL, 1, &c).is_err(), "too large");
        // Wherever the address in the feed points, only the file beside the feed is read.
        let dest = dir.path().join("got");
        t.download("https://anywhere/x/y/rvox-1.2.3-windows-x64.zip", &dest, 10, &Progress::new(3), &c).unwrap();
        assert_eq!(std::fs::read(&dest).unwrap(), b"zip");
        for bad in ["https://github.com/x/..", "file:///etc/passwd", "x/rvox-../secret-windows-x64.zip", "x/rvox-1.2.3-windows-x64.zip.exe", "x/other.zip"] {
            assert!(t.file_for(bad).is_err(), "{bad}");
        }
        assert_eq!(t.file_for("https://h/changes.json").unwrap(), dir.path().join("changes.json"));
    }
}
