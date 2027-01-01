//! Checking for a newer release, with nsh's updater: each release carries a
//! `latest.json` (written by `cargo xtask latest-json`) naming the file for
//! every system with its SHA-256 and size. An installed Windows app can update
//! itself: it runs that release's installer silently, which opens the app
//! again. Elsewhere the app offers the release's page.
//!
//! nsh can also swap an app's files itself, but on Windows that would take the
//! uninstaller and a custom client's settings with it and leave the service on
//! the old program, so the installer does the installing.
//!
//! Requests go through the proxy set in Settings, like the server connection.

use anyhow::{anyhow, bail, Context, Result};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};

/// Where releases are published; `nsh.json`'s `"updater"` says the same.
pub const REPO: &str = "FablePeak/orbitdesk";

/// The app's `nsh.json`: its id and where its updates are.
const NSH_JSON: &str = include_str!("../nsh.json");

/// A newer release, or this one when there is nothing newer.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Release {
    /// e.g. `0.2.0`.
    pub version: String,
    /// The release's page, for people to download by hand.
    pub page: String,
    /// The file for this system, when this repository publishes one.
    pub file: Option<Asset>,
}

/// A file of a release, and what it must hash to.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Asset {
    pub url: String,
    pub sha256: String,
    pub size: Option<u64>,
}

/// nsh's updater settings for a copy of the app at `version`.
fn settings(version: &str) -> Result<nsh_updater::Config> {
    let app: serde_json::Value = serde_json::from_str(NSH_JSON)?;
    let mut updater = app["updater"].clone();
    updater["id"] = app["id"].clone();
    updater["version"] = version.into();
    Ok(nsh_updater::Config::parse(&serde_json::to_vec(&updater)?)?)
}

/// The latest release that isn't a draft or a prerelease.
pub async fn latest() -> Result<Release> {
    let config = settings(current())?;
    let manifest = match get(&config.manifest_url(), 1 << 20).await {
        // No release carries one yet, so there is nothing newer.
        Err(e) if e.to_string().ends_with("HTTP 404") => return Ok(nothing_newer(&config)),
        r => r?,
    };
    // With a public key in nsh.json, an unsigned manifest is refused.
    let signature = match config.signature_url() {
        Some(url) => Some(get(&url, 1 << 12).await?),
        None => None,
    };
    read(&config, &manifest, signature.as_deref(), &nsh_updater::platform())
}

fn nothing_newer(config: &nsh_updater::Config) -> Release {
    Release { version: config.version.clone(), page: format!("https://github.com/{REPO}/releases"), file: None }
}

/// What `manifest` offers a copy on `platform`.
fn read(config: &nsh_updater::Config, manifest: &[u8], signature: Option<&[u8]>, platform: &str) -> Result<Release> {
    let releases = format!("https://github.com/{REPO}/releases");
    let Some(found) = config.check(manifest, signature, platform)? else {
        return Ok(nothing_newer(config));
    };
    // Only files this repository publishes are ever run.
    let ours = format!("{releases}/download/");
    let file = found.sha256.filter(|_| found.url.starts_with(&ours)).map(|sha256| Asset { url: found.url.clone(), sha256, size: found.size });
    Ok(Release { page: format!("{releases}/tag/v{}", found.version), version: found.version, file })
}

/// Whether this app takes updates from the public releases: not a custom
/// client, whose settings and branding come from its own server.
pub fn allowed(cfg: &crate::config::Config) -> bool {
    option_env!("ORBITDESK_BUILTIN_CONFIG").is_none() && cfg.provision_key.is_none() && cfg.provision == Default::default()
}

/// Whether `latest` is a higher version than `current` (`x.y.z`, numbers
/// compared one by one; anything after `-` or `+` is ignored).
pub fn newer(latest: &str, current: &str) -> bool {
    fn parts(v: &str) -> Vec<u64> {
        v.trim_start_matches('v').split(['-', '+']).next().unwrap_or("").split('.').map(|p| p.parse().unwrap_or(0)).collect()
    }
    let (mut a, mut b) = (parts(latest), parts(current));
    let n = a.len().max(b.len());
    a.resize(n, 0);
    b.resize(n, 0);
    a > b
}

/// This build's version.
pub fn current() -> &'static str {
    env!("CARGO_PKG_VERSION")
}

/// The installer of `release`, when the app can install it by itself: only an
/// installed Windows app.
pub fn installer(release: &Release) -> Option<&Asset> {
    if !cfg!(windows) || !installed() {
        return None;
    }
    release.file.as_ref().filter(|f| f.url.ends_with("-windows-x86_64-setup.exe"))
}

/// Whether this copy was put here by the Windows installer (its uninstaller
/// sits beside it).
pub fn installed() -> bool {
    std::env::current_exe().ok().and_then(|e| e.parent().map(|d| d.join("uninstall.exe").exists())).unwrap_or(false)
}

/// Whether this copy was installed for everyone, so its installer needs
/// administrator rights: as the installer wrote it down, and where nothing did
/// (the .msi, the .zip), by whether it is in Program Files.
pub(crate) fn installed_for_everyone() -> bool {
    let Ok(exe) = std::env::current_exe() else { return false };
    let program_files: Vec<PathBuf> = ["ProgramFiles", "ProgramW6432"].iter().filter_map(std::env::var_os).map(PathBuf::from).collect();
    for_everyone(&exe, &written_for_everyone(), &program_files)
}

fn for_everyone(exe: &Path, written: &[PathBuf], program_files: &[PathBuf]) -> bool {
    // One spelling for each: with "\\?\" or without, and in any case.
    let full = |path: &Path| std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    let exe = full(exe);
    exe.parent().is_some_and(|dir| written.iter().any(|found| full(found) == dir)) || program_files.iter().any(|folder| exe.starts_with(full(folder)))
}

/// The folders the installer wrote down for installs for everyone: its own and
/// a custom client's.
#[cfg(windows)]
fn written_for_everyone() -> Vec<PathBuf> {
    use winreg::{enums::HKEY_LOCAL_MACHINE, RegKey};
    let Ok(all) = RegKey::predef(HKEY_LOCAL_MACHINE).open_subkey(r"Software\Microsoft\Windows\CurrentVersion\Uninstall") else { return Vec::new() };
    all.enum_keys()
        .flatten()
        .filter(|name| name == "Orbitdesk" || name.starts_with("Orbitdesk-"))
        .filter_map(|name| all.open_subkey(name).ok()?.get_value::<String, _>("InstallLocation").ok())
        .map(PathBuf::from)
        .collect()
}

#[cfg(not(windows))]
fn written_for_everyone() -> Vec<PathBuf> {
    Vec::new()
}

/// Whether `data` is the file the manifest named.
fn verify(file: &Asset, data: &[u8]) -> Result<()> {
    let mut check = nsh_updater::Download::new(&file.sha256, file.size);
    check.update(data)?;
    check.finish()?;
    Ok(())
}

/// Download the installer, check it against the manifest, and run it
/// silently. The installer opens the app again when it's done (in the tray
/// when `in_tray`), so the caller quits right after.
pub async fn install(release: &Release, in_tray: bool) -> Result<()> {
    let file = installer(release).context("this copy can't update itself; download the new version instead")?;
    let data = get(&file.url, 512 << 20).await?;
    verify(file, &data)?;
    let dir = std::env::temp_dir().join(format!("orbitdesk-update-{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(&dir)?;
    let path = dir.join(format!("orbitdesk-{}-setup.exe", release.version));
    std::fs::write(&path, &data)?;
    run_installer(&path, &installer_args(installed_for_everyone(), in_tray))
}

fn installer_args(for_everyone: bool, in_tray: bool) -> Vec<String> {
    let mut args = vec!["/S".to_string()];
    if for_everyone {
        args.push("/ALLUSERS".into());
    }
    if in_tray {
        args.push("/TRAY".into());
    }
    args
}

#[cfg(windows)]
fn run_installer(path: &std::path::Path, args: &[String]) -> Result<()> {
    // The installer asks for administrator rights itself (a UAC prompt) when
    // the app was installed for everyone.
    if args.iter().any(|a| a == "/ALLUSERS") {
        use std::os::windows::ffi::OsStrExt;
        use windows::core::PCWSTR;
        let wide = |s: &std::ffi::OsStr| s.encode_wide().chain(Some(0)).collect::<Vec<u16>>();
        let file = wide(path.as_os_str());
        let params = wide(std::ffi::OsStr::new(&args.join(" ")));
        let verb = wide(std::ffi::OsStr::new("runas"));
        let r = unsafe {
            windows::Win32::UI::Shell::ShellExecuteW(None, PCWSTR(verb.as_ptr()), PCWSTR(file.as_ptr()), PCWSTR(params.as_ptr()), PCWSTR::null(), windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL)
        };
        if r.0 as isize <= 32 {
            bail!("the installer didn't start (administrator rights were refused?)");
        }
        return Ok(());
    }
    std::process::Command::new(path).args(args).spawn().map(drop).map_err(|e| anyhow!("the installer didn't start: {e}"))
}

#[cfg(not(windows))]
fn run_installer(_: &std::path::Path, _: &[String]) -> Result<()> {
    bail!("only the Windows app updates itself")
}

// --- HTTPS ---------------------------------------------------------------------

/// GET an https:// address and return the body (redirects followed, at most
/// `limit` bytes).
pub async fn get(url: &str, limit: usize) -> Result<Vec<u8>> {
    let mut url = url.to_string();
    for _ in 0..5 {
        let r = tokio::time::timeout(Duration::from_secs(120), get_once(&url, limit)).await.context("the download timed out")??;
        match r {
            Answer::Body(b) => return Ok(b),
            Answer::Redirect(to) => url = to,
        }
    }
    bail!("too many redirects")
}

enum Answer {
    Body(Vec<u8>),
    Redirect(String),
}

fn split_url(url: &str) -> Result<(String, u16, String)> {
    let rest = url.strip_prefix("https://").context("only https:// addresses")?;
    let (authority, path) = match rest.find('/') {
        Some(i) => (&rest[..i], &rest[i..]),
        None => (rest, "/"),
    };
    if authority.contains('@') || authority.is_empty() {
        bail!("bad address");
    }
    let (host, port) = match authority.rsplit_once(':') {
        Some((h, p)) => (h, p.parse().context("bad port")?),
        None => (authority, 443),
    };
    Ok((host.to_string(), port, path.to_string()))
}

// ring has no post-quantum key exchange; this only fetches public files.
#[allow(deprecated)]
async fn get_once(url: &str, limit: usize) -> Result<Answer> {
    let (host, port, path) = split_url(url)?;
    let tcp = orbitdesk_proto::transport::tcp_connect(&host, port).await?;
    let mut roots = rustls::RootCertStore::empty();
    roots.extend(webpki_roots::TLS_SERVER_ROOTS.iter().cloned());
    // A company proxy that inspects TLS has its own root: the usual variable
    // names a PEM file with it.
    if let Some(file) = std::env::var_os("SSL_CERT_FILE") {
        use rustls::pki_types::{pem::PemObject, CertificateDer};
        if let Ok(certs) = CertificateDer::pem_file_iter(&file) {
            roots.add_parsable_certificates(certs.flatten());
        }
    }
    let config = rustls::ClientConfig::builder_with_provider(Arc::new(rustls::crypto::ring::default_provider()))
        .with_safe_default_protocol_versions()?
        .with_root_certificates(roots)
        .with_no_client_auth();
    let name = rustls::pki_types::ServerName::try_from(host.clone()).context("bad host name")?;
    let mut tls = tokio_rustls::TlsConnector::from(Arc::new(config)).connect(name, tcp).await.with_context(|| format!("TLS with {host}"))?;
    request(&mut tls, &host, &path, limit, url).await
}

async fn request<S: AsyncRead + AsyncWrite + Unpin>(s: &mut S, host: &str, path: &str, limit: usize, url: &str) -> Result<Answer> {
    let req = format!(
        "GET {path} HTTP/1.1\r\nHost: {host}\r\nUser-Agent: orbitdesk-updater/{}\r\nAccept: application/vnd.github+json, application/octet-stream, */*\r\nConnection: close\r\n\r\n",
        current()
    );
    s.write_all(req.as_bytes()).await?;
    let mut raw = Vec::new();
    // Headers, then the body; read until the server closes (Connection: close).
    let mut buf = [0u8; 16384];
    loop {
        let n = match s.read(&mut buf).await {
            Ok(n) => n,
            // Servers often skip TLS close_notify; what was read counts.
            Err(e) if e.kind() == std::io::ErrorKind::UnexpectedEof => 0,
            Err(e) => return Err(e.into()),
        };
        if n == 0 {
            break;
        }
        raw.extend_from_slice(&buf[..n]);
        if raw.len() > limit + 65536 {
            bail!("the answer is too big");
        }
    }
    parse_response(&raw, limit, url)
}

fn parse_response(raw: &[u8], limit: usize, url: &str) -> Result<Answer> {
    let end = raw.windows(4).position(|w| w == b"\r\n\r\n").context("bad answer")?;
    let head = std::str::from_utf8(&raw[..end]).context("bad answer")?;
    let mut lines = head.split("\r\n");
    let status: u16 = lines.next().and_then(|l| l.split_whitespace().nth(1)).and_then(|s| s.parse().ok()).context("bad answer")?;
    let headers: Vec<(String, String)> = lines.filter_map(|l| l.split_once(':')).map(|(k, v)| (k.trim().to_ascii_lowercase(), v.trim().to_string())).collect();
    let header = |k: &str| headers.iter().find(|(h, _)| h == k).map(|(_, v)| v.as_str());
    if (300..400).contains(&status) {
        let to = header("location").context("redirect without an address")?;
        let to = if to.starts_with('/') {
            let (host, port, _) = split_url(url)?;
            format!("https://{host}{}{to}", if port == 443 { String::new() } else { format!(":{port}") })
        } else {
            to.to_string()
        };
        if !to.starts_with("https://") {
            bail!("redirected away from https");
        }
        return Ok(Answer::Redirect(to));
    }
    if status != 200 {
        bail!("{url}: HTTP {status}");
    }
    let mut body = raw[end + 4..].to_vec();
    if header("transfer-encoding").is_some_and(|v| v.eq_ignore_ascii_case("chunked")) {
        body = unchunk(&body)?;
    } else if let Some(len) = header("content-length").and_then(|v| v.parse::<usize>().ok()) {
        if body.len() < len {
            bail!("the download stopped early");
        }
        body.truncate(len);
    }
    if body.len() > limit {
        bail!("the answer is too big");
    }
    Ok(Answer::Body(body))
}

fn unchunk(mut b: &[u8]) -> Result<Vec<u8>> {
    let mut out = Vec::new();
    loop {
        let eol = b.windows(2).position(|w| w == b"\r\n").ok_or_else(|| anyhow!("bad chunk"))?;
        let size = std::str::from_utf8(&b[..eol])?.split(';').next().unwrap_or("").trim();
        let size = usize::from_str_radix(size, 16).context("bad chunk size")?;
        b = &b[eol + 2..];
        if size == 0 {
            return Ok(out);
        }
        if b.len() < size + 2 {
            bail!("the download stopped early");
        }
        out.extend_from_slice(&b[..size]);
        b = &b[size + 2..];
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 0.1.2 knows no `/TRAY`, and a newer app passes it only when its window
    /// is put away: a newer installer must take every one of these lines.
    #[test]
    fn what_the_installer_is_started_with() {
        assert_eq!(installer_args(false, false), ["/S"]);
        assert_eq!(installer_args(true, false), ["/S", "/ALLUSERS"]);
        assert_eq!(installer_args(true, true), ["/S", "/ALLUSERS", "/TRAY"]);
    }

    #[cfg(windows)]
    #[test]
    fn for_everyone_is_what_the_installer_wrote_down() {
        let root = std::env::temp_dir().join(format!("orbitdesk-everyone-{}", std::process::id()));
        let (here, other) = (root.join("Apps").join("Orbitdesk"), root.join("Other"));
        std::fs::create_dir_all(&here).unwrap();
        std::fs::create_dir_all(&other).unwrap();
        let exe = here.join("orbitdesk.exe");
        std::fs::write(&exe, b"not a program").unwrap();
        let nowhere = [root.join("Program Files")];
        let plain = here.display().to_string();
        for written in [plain.clone(), format!(r"\\?\{plain}"), plain.to_uppercase(), format!(r"{plain}\"), plain.replace('\\', "/")] {
            let written = [PathBuf::from(&written)];
            assert!(for_everyone(&exe, &written, &nowhere), "{written:?}");
            assert!(for_everyone(&std::fs::canonicalize(&exe).unwrap(), &written, &nowhere), "{written:?}");
        }
        for another in [other, root.join("Apps"), root.join("gone"), PathBuf::new()] {
            assert!(!for_everyone(&exe, std::slice::from_ref(&another), &nowhere), "{another:?}");
        }
        // With nothing written down, Program Files says.
        assert!(!for_everyone(&exe, &[], &nowhere));
        assert!(for_everyone(&exe, &[], &[root.join("Apps")]));
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn versions() {
        assert!(newer("0.2.0", "0.1.9"));
        assert!(newer("v1.0", "0.9.9"));
        assert!(newer("0.1.10", "0.1.9"));
        assert!(!newer("0.1.0", "0.1.0"));
        assert!(!newer("0.1.0-rc1", "0.1.0"));
        assert!(!newer("0.0.9", "0.1.0"));
    }

    fn manifest(version: &str, id: &str) -> Vec<u8> {
        let sha256 = nsh_updater::sha256(b"abc");
        let ours = format!("https://github.com/{REPO}/releases/download/v{version}");
        serde_json::json!({"id": id, "version": version, "platforms": {
            "windows-x86_64": {"url": format!("{ours}/orbitdesk-{version}-windows-x86_64-setup.exe"), "sha256": sha256, "size": 3},
            "linux-x86_64": {"url": "https://example.com/orbitdesk.tar.gz", "sha256": sha256, "size": 3},
        }})
        .to_string()
        .into_bytes()
    }

    #[test]
    fn releases() {
        let config = settings("0.1.0").unwrap();
        assert_eq!(config.manifest_url(), format!("https://github.com/{REPO}/releases/latest/download/latest.json"));
        let id = "io.github.fablepeak.orbitdesk";

        let new = read(&config, &manifest("9.0.0", id), None, "windows-x86_64").unwrap();
        assert_eq!(new.version, "9.0.0");
        assert_eq!(new.page, format!("https://github.com/{REPO}/releases/tag/v9.0.0"));
        let file = new.file.unwrap();
        assert!(verify(&file, b"abc").is_ok());
        assert!(verify(&file, b"abd").is_err(), "another file");
        assert!(verify(&file, b"abcd").is_err(), "another size");

        let elsewhere = read(&config, &manifest("9.0.0", id), None, "linux-x86_64").unwrap();
        assert!(elsewhere.file.is_none(), "files hosted elsewhere are never run");

        let old = read(&config, &manifest("0.0.9", id), None, "windows-x86_64").unwrap();
        assert!(!newer(&old.version, "0.1.0") && old.file.is_none());

        assert!(read(&config, &manifest("9.0.0", "com.example.other"), None, "windows-x86_64").is_err());
        assert!(read(&config, b"not a manifest", None, "windows-x86_64").is_err());
    }

    #[test]
    fn answers() {
        let ok = b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n5\r\nhello\r\n6\r\n world\r\n0\r\n\r\n";
        assert!(matches!(parse_response(ok, 100, "https://a/").unwrap(), Answer::Body(b) if b == b"hello world"));
        let sized = b"HTTP/1.1 200 OK\r\nContent-Length: 3\r\n\r\nabc";
        assert!(matches!(parse_response(sized, 100, "https://a/").unwrap(), Answer::Body(b) if b == b"abc"));
        let moved = b"HTTP/1.1 302 Found\r\nLocation: /next\r\n\r\n";
        assert!(matches!(parse_response(moved, 100, "https://h.example/x").unwrap(), Answer::Redirect(u) if u == "https://h.example/next"));
        let plain = b"HTTP/1.1 302 Found\r\nLocation: http://h/x\r\n\r\n";
        assert!(parse_response(plain, 100, "https://h/").is_err());
        assert!(parse_response(b"HTTP/1.1 404 Not Found\r\n\r\n", 100, "https://h/").is_err());
        assert!(parse_response(sized, 2, "https://h/").is_err());
    }

    /// Talks to GitHub; run with `cargo test -p orbitdesk -- --ignored latest_release`.
    #[test]
    #[ignore]
    fn latest_release() {
        let rt = tokio::runtime::Runtime::new().unwrap();
        if let Some(p) = std::env::var("ORBITDESK_TEST_HTTP_PROXY").ok() {
            orbitdesk_proto::transport::set_proxy(Some(orbitdesk_proto::transport::Proxy { kind: orbitdesk_proto::transport::ProxyKind::Http, addr: p, user: String::new(), pass: String::new() }));
        }
        match rt.block_on(latest()) {
            Ok(r) => println!("{r:?}"),
            Err(e) => println!("{e:#}"),
        }
    }
}
