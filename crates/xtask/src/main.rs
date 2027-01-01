//! Release build steps, in Rust so the repository needs no shell scripts:
//!
//! - `cargo xtask web [OUT]`: the browser parts orbitdeskd serves at
//!   `/web/assets/` (default `target/web`): the web client (crates/orbitdesk-web)
//!   and the console's behaviours (crates/orbitdesk-console) built to
//!   WebAssembly, and `web-client.js` and `console.js`, the one-line modules
//!   that start each (browsers start WebAssembly from a script). Installs
//!   the wasm-bindgen command that matches Cargo.lock when it's missing.
//! - `cargo xtask deb VERSION BIN OUT`: the app's Debian package, with its
//!   dependencies read from the libraries the binary links (dpkg-shlibdeps).
//! - `cargo xtask rpm VERSION BIN OUT`: the app's RPM package (rpmbuild
//!   finds its library dependencies).
//! - `cargo xtask appimage VERSION BIN OUT`: the app as an AppImage, built by
//!   `appimagetool` (on the PATH, or `APPIMAGETOOL`).
//! - `cargo xtask windows-installer VERSION EXE OUT`: the Windows installer
//!   (crates/orbitdesk-setup) with `EXE` inside it, plus its uninstaller.
//! - `cargo xtask msi VERSION EXE OUT`: the Windows Installer package for
//!   deploying to many computers, built by WiX (`wix` on the PATH). It
//!   installs for everyone and adds the service unless `SERVICE=0`
//!   (one that is there already is kept).
//! - `cargo xtask imports EXE...`: fails when a Windows program needs a
//!   library Windows doesn't bring, such as the C runtime.
//! - `cargo xtask latest-json VERSION DIST`: `latest.json`, what the app's
//!   updater reads, from the release files in `DIST`. Signed with
//!   `ORBITDESK_UPDATE_KEY` once nsh.json names a public key.
//!
//! Set `CARGO_LOCKED=--locked` to build with the exact Cargo.lock.

mod imports;

use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{exit, Command};

type Result<T = ()> = std::result::Result<T, String>;

fn main() {
    let args: Vec<String> = env::args().skip(1).collect();
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    let done = match args.as_slice() {
        ["web"] => web(&root().join("target/web")),
        ["web", out] => web(Path::new(out)),
        ["deb", version, bin, out] => deb(version, Path::new(bin), Path::new(out)),
        ["rpm", version, bin, out] => rpm(version, Path::new(bin), Path::new(out)),
        ["appimage", version, bin, out] => appimage(version, Path::new(bin), Path::new(out)),
        ["windows-installer", version, exe, out] => windows_installer(version, Path::new(exe), Path::new(out)),
        ["msi", version, exe, out] => msi(version, Path::new(exe), Path::new(out)),
        ["latest-json", version, dist] => latest_json(version, Path::new(dist)),
        ["imports", programs @ ..] if !programs.is_empty() => imports::check(programs),
        _ => Err("usage: cargo xtask web [OUT] | deb|rpm|appimage VERSION BIN OUT | windows-installer|msi VERSION EXE OUT | latest-json VERSION DIST | imports EXE...".into()),
    };
    if let Err(e) = done {
        eprintln!("xtask: {e}");
        exit(1);
    }
}

/// The workspace folder (this crate is crates/xtask).
fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..").canonicalize().expect("workspace folder")
}

fn target_dir() -> PathBuf {
    env::var_os("CARGO_TARGET_DIR").map(PathBuf::from).unwrap_or_else(|| root().join("target"))
}

fn cargo() -> Command {
    let mut c = Command::new(env::var_os("CARGO").unwrap_or_else(|| "cargo".into()));
    c.current_dir(root());
    c
}

/// Runs a command, failing with its name if it can't start or doesn't succeed.
fn run(c: &mut Command) -> Result {
    let name = format!("{:?}", c.get_program());
    let status = c.status().map_err(|e| format!("{name} didn't start: {e}"))?;
    if status.success() {
        Ok(())
    } else {
        Err(format!("{name} failed ({status})"))
    }
}

/// Runs a command and returns what it printed.
fn output(c: &mut Command) -> Result<String> {
    let name = format!("{:?}", c.get_program());
    let o = c.output().map_err(|e| format!("{name} didn't start: {e}"))?;
    if !o.status.success() {
        return Err(format!("{name} failed: {}", String::from_utf8_lossy(&o.stderr).trim()));
    }
    Ok(String::from_utf8_lossy(&o.stdout).into_owned())
}

fn locked(c: &mut Command) -> &mut Command {
    if let Ok(flag) = env::var("CARGO_LOCKED") {
        if !flag.is_empty() {
            c.arg(flag);
        }
    }
    c
}

fn write(path: &Path, text: &str) -> Result {
    fs::write(path, text).map_err(|e| format!("can't write {}: {e}", path.display()))
}

/// The version of a package in Cargo.lock.
fn locked_version(package: &str) -> Result<String> {
    let lock = fs::read_to_string(root().join("Cargo.lock")).map_err(|e| format!("Cargo.lock: {e}"))?;
    let mut lines = lock.lines();
    while let Some(line) = lines.next() {
        if line == format!("name = \"{package}\"") {
            if let Some(v) = lines.next().and_then(|l| l.strip_prefix("version = \"")) {
                return Ok(v.trim_end_matches('"').to_string());
            }
        }
    }
    Err(format!("{package} isn't in Cargo.lock"))
}

fn web(out: &Path) -> Result {
    let version = locked_version("wasm-bindgen")?;
    let have = Command::new("wasm-bindgen").arg("--version").output().ok().map(|o| String::from_utf8_lossy(&o.stdout).into_owned());
    if have.as_deref().and_then(|v| v.split_whitespace().nth(1)) != Some(version.as_str()) {
        run(cargo().args(["install", "wasm-bindgen-cli", "--locked", "--version", &version]))?;
    }
    // Only needs doing once; fine if rustup isn't there and the target is.
    let _ = Command::new("rustup").args(["target", "add", "wasm32-unknown-unknown"]).status();
    run(locked(cargo().args(["build", "-p", "orbitdesk-web", "-p", "orbitdesk-console", "--target", "wasm32-unknown-unknown", "--profile", "wasm"])))?;
    fs::create_dir_all(out).map_err(|e| format!("can't make {}: {e}", out.display()))?;
    let wasm = target_dir().join("wasm32-unknown-unknown/wasm");
    for name in ["orbitdesk_web", "orbitdesk_console"] {
        run(Command::new("wasm-bindgen")
            .args(["--target", "web", "--no-typescript", "--remove-name-section", "--remove-producers-section", "--out-dir"])
            .arg(out)
            .arg(wasm.join(format!("{name}.wasm"))))?;
    }
    // If the web client can't load (say its .wasm is missing), the page says
    // so instead of showing "Loading…" for ever.
    write(
        &out.join("web-client.js"),
        r#"import init from "./orbitdesk_web.js";
init({ module_or_path: "/web/assets/orbitdesk_web_bg.wasm" }).catch((e) => {
  const m = document.getElementById("w-msg");
  if (m) m.textContent = "The web client didn't load: " + e;
  document.getElementById("w-loading")?.setAttribute("hidden", "");
});
"#,
    )?;
    write(
        &out.join("console.js"),
        r#"import init from "./orbitdesk_console.js";
init({ module_or_path: "/web/assets/orbitdesk_console_bg.wasm" });
"#,
    )?;
    for entry in fs::read_dir(out).map_err(|e| e.to_string())?.flatten() {
        let len = entry.metadata().map(|m| m.len()).unwrap_or(0);
        println!("{len:>10}  {}", entry.path().display());
    }
    Ok(())
}

/// Copies a file and sets its Unix mode.
fn install(from: &Path, to: &Path, mode: u32) -> Result {
    fs::copy(from, to).map_err(|e| format!("can't copy {} to {}: {e}", from.display(), to.display()))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(to, fs::Permissions::from_mode(mode)).map_err(|e| e.to_string())?;
    }
    #[cfg(not(unix))]
    let _ = mode;
    Ok(())
}

fn dir_size(path: &Path) -> u64 {
    match fs::symlink_metadata(path) {
        Ok(m) if m.is_dir() => fs::read_dir(path).map(|d| d.flatten().map(|e| dir_size(&e.path())).sum()).unwrap_or(0),
        Ok(m) => m.len(),
        Err(_) => 0,
    }
}

/// The app's mark until it has a logo (the same as the tray icon): a white
/// "T" on a rounded square in the Material primary color.
const ICON_SVG: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 32 32" width="256" height="256"><rect width="32" height="32" rx="7" fill="#6750a4"/><path d="M8 7h16v4h-6v14h-4V11H8z" fill="#fff"/></svg>
"##;

fn mkdirs(base: &Path, dirs: &[&str]) -> Result {
    for d in dirs {
        fs::create_dir_all(base.join(d)).map_err(|e| format!("can't make {}: {e}", base.join(d).display()))?;
    }
    Ok(())
}

/// The licence of the interface's font, which is inside the app: it goes where
/// the app goes.
const FONT_LICENSE: &str = "crates/orbitdesk/assets/fonts/bevietnampro/OFL.txt";

/// The app's files under `usr/` in `dir`, as Linux packages install them.
fn linux_tree(bin: &Path, dir: &Path) -> Result {
    let root = root();
    mkdirs(dir, &["usr/bin", "usr/share/applications", "usr/share/doc/orbitdesk", "usr/share/icons/hicolor/scalable/apps"])?;
    install(bin, &dir.join("usr/bin/orbitdesk"), 0o755)?;
    install(&root.join("packaging/linux/orbitdesk.desktop"), &dir.join("usr/share/applications/orbitdesk.desktop"), 0o644)?;
    install(&root.join("LICENSE"), &dir.join("usr/share/doc/orbitdesk/copyright"), 0o644)?;
    install(&root.join(FONT_LICENSE), &dir.join("usr/share/doc/orbitdesk/BeVietnamPro-OFL.txt"), 0o644)?;
    write(&dir.join("usr/share/icons/hicolor/scalable/apps/orbitdesk.svg"), ICON_SVG)
}

/// A scratch folder for one package build, emptied first.
fn scratch(name: &str) -> Result<PathBuf> {
    let work = env::temp_dir().join(format!("orbitdesk-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&work);
    fs::create_dir_all(&work).map_err(|e| e.to_string())?;
    Ok(work)
}

/// What the packages' scripts share (see the file).
const PACKAGE_SH: &str = include_str!("../../../packaging/linux/package.sh");

/// The Debian maintainer scripts: what each does besides what they all share.
/// `remove` and `purge` stop the services; an upgrade restarts them.
const DEB_SCRIPTS: [(&str, &str); 3] = [
    ("prerm", "case \"${1:-}\" in remove) when_safe remove_now ;; esac"),
    ("postinst", "case \"${1:-}\" in configure) [ -n \"${2:-}\" ] && when_safe restart_now ;; esac"),
    ("postrm", "case \"${1:-}\" in purge) when_safe purge_now ;; esac"),
];

/// The same as RPM scriptlets, which get the number of versions that stay.
/// RPM has no purge: settings stay.
const RPM_SCRIPTS: [(&str, &str); 2] = [
    ("post", "[ \"${1:-1}\" -ge 2 ] && when_safe restart_now"),
    ("preun", "[ \"${1:-1}\" = 0 ] && when_safe remove_now"),
];

/// One package script. It always succeeds: a failing one would leave the
/// package half installed or impossible to remove.
fn package_script(what: &str) -> String {
    format!("#!/bin/sh\n{}\n{what}\nexit 0\n", PACKAGE_SH.replace("\r\n", "\n"))
}

/// What the app opens by name while it runs, so that neither
/// `dpkg-shlibdeps` nor rpmbuild sees it: the Debian package, and the file,
/// which RPM distributions ask by. GTK (through libepoxy) and wgpu open these,
/// and without them the app ends at its start.
const OPENED: [(&str, &str); 3] = [("libegl1", "libEGL.so.1"), ("libgles2", "libGLESv2.so.2"), ("libgl1", "libGL.so.1")];
/// As Vulkan, which only some cards have.
const OPENED_IF_THERE: [(&str, &str); 1] = [("libvulkan1", "libvulkan.so.1")];

/// The `.deb`'s lines about what it needs; `found` is what `dpkg-shlibdeps` saw.
fn deb_needs(found: &str) -> String {
    let needed: Vec<&str> = [found].into_iter().filter(|f| !f.is_empty()).chain(OPENED.map(|o| o.0)).collect();
    format!("Depends: {}\nRecommends: {}", needed.join(", "), OPENED_IF_THERE.map(|o| o.0).join(", "))
}

/// The same lines of the `.rpm`; `bits` marks the 64-bit ones.
fn rpm_needs(bits: &str) -> String {
    let lines = |word: &str, these: &[(&str, &str)]| these.iter().map(|(_, file)| format!("{word}: {file}{bits}\n")).collect::<String>();
    lines("Requires", &OPENED) + &lines("Recommends", &OPENED_IF_THERE)
}

fn deb(version: &str, bin: &Path, out: &Path) -> Result {
    let arch = output(Command::new("dpkg").arg("--print-architecture"))?.trim().to_string();
    let work = scratch("deb")?;
    let pkg = work.join(format!("orbitdesk_{version}_{arch}"));
    mkdirs(&pkg, &["DEBIAN", "../debian"])?;
    linux_tree(bin, &pkg)?;
    // dpkg-shlibdeps wants a debian/control next to it.
    write(&work.join("debian/control"), "Source: orbitdesk\n")?;
    let shlibs = output(Command::new("dpkg-shlibdeps").current_dir(&work).arg("-O").arg(pkg.join("usr/bin/orbitdesk")))?;
    let deps = shlibs.lines().find_map(|l| l.strip_prefix("shlibs:Depends=")).unwrap_or("").trim().to_string();
    let size = dir_size(&pkg.join("usr")).div_ceil(1024);
    let needs = deb_needs(&deps);
    write(
        &pkg.join("DEBIAN/control"),
        &format!(
            "Package: orbitdesk
Version: {version}
Architecture: {arch}
Maintainer: Orbitdesk <https://github.com/FablePeak/orbitdesk>
Installed-Size: {size}
{needs}
Section: net
Priority: optional
Homepage: https://github.com/FablePeak/orbitdesk
Description: Remote desktop: share this screen or control another computer
 Orbitdesk connects to other computers by ID through your own self-hosted
 server, with screen sharing, remote control, file transfer, chat and more.
"
        ),
    )?;
    for (name, what) in DEB_SCRIPTS {
        let path = pkg.join("DEBIAN").join(name);
        write(&path, &package_script(what))?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).map_err(|e| e.to_string())?;
        }
    }
    fs::create_dir_all(out).map_err(|e| e.to_string())?;
    let file = out.join(format!("orbitdesk_{version}_{arch}.deb"));
    run(Command::new("dpkg-deb").args(["--root-owner-group", "--build"]).arg(&pkg).arg(&file))?;
    let _ = fs::remove_dir_all(&work);
    println!("{}", file.display());
    Ok(())
}

fn rpm(version: &str, bin: &Path, out: &Path) -> Result {
    if version.contains('-') {
        return Err(format!("RPM versions can't have a dash: {version}"));
    }
    let work = scratch("rpm")?;
    let tree = work.join("tree");
    linux_tree(bin, &tree)?;
    let spec = work.join("orbitdesk.spec");
    write(
        &spec,
        &format!(
            "Name: orbitdesk
Version: {version}
Release: 1
Summary: Remote desktop: share this screen or control another computer
License: MIT
URL: https://github.com/FablePeak/orbitdesk
{needs}%global debug_package %{{nil}}
%global _build_id_links none
%global __strip /bin/true

%description
Orbitdesk connects to other computers by ID through your own self-hosted
server, with screen sharing, remote control, file transfer, chat and more.

%install
cp -a {tree}/usr %{{buildroot}}/

%files
/usr/bin/orbitdesk
/usr/share/applications/orbitdesk.desktop
/usr/share/icons/hicolor/scalable/apps/orbitdesk.svg
%license /usr/share/doc/orbitdesk/copyright
%license /usr/share/doc/orbitdesk/BeVietnamPro-OFL.txt
{scripts}",
            tree = tree.display(),
            needs = rpm_needs(if cfg!(target_pointer_width = "64") { "()(64bit)" } else { "" }),
            // A % in a scriptlet would be taken for a macro.
            scripts = RPM_SCRIPTS.map(|(section, what)| format!("\n%{section}\n{}", package_script(what).replace('%', "%%"))).concat()
        ),
    )?;
    let rpms = work.join("rpms");
    run(Command::new("rpmbuild")
        .arg("-bb")
        .arg("--define")
        .arg(format!("_topdir {}", work.join("top").display()))
        .arg("--define")
        .arg(format!("_rpmdir {}", rpms.display()))
        .arg("--define")
        .arg("_build_name_fmt %{NAME}-%{VERSION}-%{RELEASE}.%{ARCH}.rpm")
        .arg(&spec))?;
    fs::create_dir_all(out).map_err(|e| e.to_string())?;
    let mut made = None;
    for e in fs::read_dir(&rpms).map_err(|e| e.to_string())?.flatten() {
        let to = out.join(e.file_name());
        fs::copy(e.path(), &to).map_err(|e| e.to_string())?;
        made = Some(to);
    }
    let file = made.ok_or("rpmbuild made no package")?;
    let _ = fs::remove_dir_all(&work);
    println!("{}", file.display());
    Ok(())
}

fn appimage(version: &str, bin: &Path, out: &Path) -> Result {
    let arch = std::env::consts::ARCH;
    let work = scratch("appimage")?;
    let app = work.join("Orbitdesk.AppDir");
    linux_tree(bin, &app)?;
    install(&root().join("packaging/linux/orbitdesk.desktop"), &app.join("orbitdesk.desktop"), 0o644)?;
    write(&app.join("orbitdesk.svg"), ICON_SVG)?;
    write(&app.join(".DirIcon"), ICON_SVG)?;
    #[cfg(unix)]
    std::os::unix::fs::symlink("usr/bin/orbitdesk", app.join("AppRun")).map_err(|e| e.to_string())?;
    fs::create_dir_all(out).map_err(|e| e.to_string())?;
    let file = out.join(format!("orbitdesk-{version}-linux-{arch}.AppImage"));
    let tool = env::var_os("APPIMAGETOOL").unwrap_or_else(|| "appimagetool".into());
    run(Command::new(tool).env("ARCH", arch).env("VERSION", version).arg("--no-appstream").arg(&app).arg(&file))?;
    let _ = fs::remove_dir_all(&work);
    println!("{}", file.display());
    Ok(())
}

/// Escapes text for an XML attribute.
fn xml(text: &str) -> String {
    text.replace('&', "&amp;").replace('"', "&quot;").replace('<', "&lt;").replace('>', "&gt;")
}

/// The MSI's WiX source. Its UpgradeCode never changes, so a newer MSI
/// replaces an older one.
fn wxs(version: &str, exe: &Path, license: &Path, font_license: &Path) -> String {
    format!(
        r#"<Wix xmlns="http://wixtoolset.org/schemas/v4/wxs">
  <Package Name="Orbitdesk" Manufacturer="Orbitdesk" Version="{version}" UpgradeCode="57264bcb-b310-40c1-91e2-737b51cc7fd5" Scope="perMachine" Compressed="yes">
    <MajorUpgrade DowngradeErrorMessage="A newer version of Orbitdesk is already installed." Schedule="afterInstallInitialize" />
    <MediaTemplate EmbedCab="yes" />
    <Property Id="SERVICE" Value="1" Secure="yes" />
    <Property Id="DESKTOPSHORTCUT" Value="0" Secure="yes" />
    <!-- Windows Installer restarts the computer by itself when a silent run finds a file it can't
         let go of, as the service holds the program, and an ordinary account may be able to start a
         repair. So it never does: it ends with 3010, and whoever installs decides on the restart.
         REBOOT is a property an ordinary account may pass on, so a repair sets it again. -->
    <Property Id="REBOOT" Value="ReallySuppress" />
    <SetProperty Id="REBOOT" Value="ReallySuppress" Before="InstallValidate" Sequence="execute" Condition="Installed AND NOT REMOVE~=&quot;ALL&quot;" />
    <!-- The command line of a service that is there, read before anything is removed: an upgrade
         takes the service away with the old version. It names whose settings the service uses, so
         nothing said to msiexec may stand in for it: what arrives is emptied before the search,
         and only the half that installs searches (a search made in the other half isn't repeated). -->
    <Property Id="SERVICEWAS">
      <RegistrySearch Id="ServiceWas" Root="HKLM" Key="SYSTEM\CurrentControlSet\Services\Orbitdesk" Name="ImagePath" Type="raw" />
    </Property>
    <SetProperty Id="SERVICEWAS" Value="" Before="AppSearch" Sequence="execute" />
    <InstallUISequence>
      <AppSearch Suppress="yes" />
    </InstallUISequence>
    <Property Id="ARPURLINFOABOUT" Value="https://github.com/FablePeak/orbitdesk" />
    <StandardDirectory Id="ProgramFiles64Folder">
      <Directory Id="INSTALLFOLDER" Name="Orbitdesk">
        <Component Id="App">
          <File Id="OrbitdeskExe" Source="{exe}" KeyPath="yes" />
          <File Id="License" Name="LICENSE.txt" Source="{license}" />
          <File Id="FontLicense" Name="BeVietnamPro-OFL.txt" Source="{font_license}" />
        </Component>
      </Directory>
    </StandardDirectory>
    <StandardDirectory Id="ProgramMenuFolder">
      <Component Id="StartMenu">
        <Shortcut Id="StartShortcut" Name="Orbitdesk" Target="[INSTALLFOLDER]orbitdesk.exe" WorkingDirectory="INSTALLFOLDER" />
        <RegistryValue Root="HKLM" Key="Software\Orbitdesk\Installer" Name="StartMenu" Type="integer" Value="1" KeyPath="yes" />
      </Component>
    </StandardDirectory>
    <StandardDirectory Id="DesktopFolder">
      <Component Id="Desktop" Condition="DESKTOPSHORTCUT = &quot;1&quot;">
        <Shortcut Id="DesktopShortcut" Name="Orbitdesk" Target="[INSTALLFOLDER]orbitdesk.exe" WorkingDirectory="INSTALLFOLDER" />
        <RegistryValue Root="HKLM" Key="Software\Orbitdesk\Installer" Name="Desktop" Type="integer" Value="1" KeyPath="yes" />
      </Component>
    </StandardDirectory>
    <Feature Id="Main">
      <ComponentRef Id="App" />
      <ComponentRef Id="StartMenu" />
      <ComponentRef Id="Desktop" />
    </Feature>
    <!-- It takes the settings folder from the command line the service had, so the computer keeps its ID. -->
    <CustomAction Id="InstallService" Directory="INSTALLFOLDER" ExeCommand="&quot;[INSTALLFOLDER]orbitdesk.exe&quot; service install [SERVICEWAS]" Execute="deferred" Impersonate="no" Return="ignore" />
    <CustomAction Id="UninstallService" Directory="INSTALLFOLDER" ExeCommand="&quot;[INSTALLFOLDER]orbitdesk.exe&quot; --uninstall-service" Execute="deferred" Impersonate="no" Return="ignore" />
    <CustomAction Id="CloseOrbitdesk" Directory="INSTALLFOLDER" ExeCommand="&quot;[System64Folder]taskkill.exe&quot; /F /IM orbitdesk.exe" Execute="deferred" Impersonate="no" Return="ignore" />
    <InstallExecuteSequence>
      <Custom Action="UninstallService" Before="RemoveFiles" Condition="REMOVE~=&quot;ALL&quot;" />
      <Custom Action="CloseOrbitdesk" After="UninstallService" Condition="REMOVE~=&quot;ALL&quot; AND NOT UPGRADINGPRODUCTCODE" />
      <!-- Only while installing, which takes an administrator: an ordinary account may be able to
           repair. A service that was there comes back, also when none is asked for. -->
      <Custom Action="InstallService" After="InstallFiles" Condition="NOT Installed AND (SERVICE = &quot;1&quot; OR SERVICEWAS)" />
    </InstallExecuteSequence>
  </Package>
</Wix>
"#,
        version = xml(version),
        exe = xml(&exe.display().to_string()),
        license = xml(&license.display().to_string()),
        font_license = xml(&font_license.display().to_string()),
    )
}

fn msi(version: &str, exe: &Path, out: &Path) -> Result {
    if !version.split('.').all(|p| p.parse::<u16>().is_ok()) {
        return Err(format!("MSI versions are numbers only, like 1.2.3: {version}"));
    }
    let exe = exe.canonicalize().map_err(|e| format!("{}: {e}", exe.display()))?;
    let work = scratch("msi")?;
    let source = work.join("orbitdesk.wxs");
    write(&source, &wxs(version, &exe, &root().join("LICENSE"), &root().join(FONT_LICENSE)))?;
    fs::create_dir_all(out).map_err(|e| e.to_string())?;
    let file = out.join(format!("orbitdesk-{version}-windows-x86_64.msi"));
    run(Command::new("wix").args(["build", "-arch", "x64", "-o"]).arg(&file).arg(&source))?;
    let _ = fs::remove_dir_all(&work);
    println!("{}", file.display());
    Ok(())
}

/// Builds crates/orbitdesk-setup twice: first on its own, which is the
/// uninstaller copied into the install folder, then with the app and that
/// uninstaller inside it, which is the installer.
fn windows_installer(version: &str, exe: &Path, out: &Path) -> Result {
    // ORBITDESK_SETUP_TARGET (say x86_64-pc-windows-gnu) builds it from another system.
    let cross = env::var("ORBITDESK_SETUP_TARGET").ok().filter(|t| !t.is_empty());
    let build = |envs: &[(&str, &Path)]| -> Result {
        let mut c = cargo();
        c.args(["build", "--release", "-p", "orbitdesk-setup"]);
        if let Some(t) = &cross {
            c.args(["--target", t]);
        }
        for (k, v) in envs {
            c.env(k, v);
        }
        run(locked(&mut c))
    };
    let built = match &cross {
        Some(t) => target_dir().join(t).join("release/orbitdesk-setup.exe"),
        None => target_dir().join("release/orbitdesk-setup.exe"),
    };
    let work = target_dir().join("orbitdesk-setup");
    fs::create_dir_all(&work).map_err(|e| e.to_string())?;
    let uninstaller = work.join("uninstall.exe");
    build(&[])?;
    fs::copy(&built, &uninstaller).map_err(|e| format!("{}: {e}", built.display()))?;
    let exe = exe.canonicalize().map_err(|e| format!("{}: {e}", exe.display()))?;
    build(&[("ORBITDESK_SETUP_APP", &exe), ("ORBITDESK_SETUP_UNINSTALLER", &uninstaller)])?;
    fs::create_dir_all(out).map_err(|e| e.to_string())?;
    let file = out.join(format!("orbitdesk-{version}-windows-x86_64-setup.exe"));
    fs::copy(&built, &file).map_err(|e| e.to_string())?;
    println!("{}", file.display());
    Ok(())
}

/// The systems the app's updater knows, and the release file of each.
const RELEASE_FILES: [(&str, &str); 4] = [
    ("windows-x86_64", "windows-x86_64-setup.exe"),
    ("macos-aarch64", "macos-aarch64.zip"),
    ("macos-x86_64", "macos-x86_64.zip"),
    ("linux-x86_64", "linux-x86_64.tar.gz"),
];

/// The app's `nsh.json`.
fn nsh_json() -> Result<serde_json::Value> {
    let path = root().join("crates/orbitdesk/nsh.json");
    let text = fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
    serde_json::from_str(&text).map_err(|e| format!("{}: {e}", path.display()))
}

/// Writes `latest.json` beside the release files in `dist`: the address in the
/// release, SHA-256 and size of each system's file.
fn latest_json(version: &str, dist: &Path) -> Result {
    let app = nsh_json()?;
    let id = app["id"].as_str().ok_or("nsh.json has no id")?;
    let repo = app["updater"]["github"].as_str().ok_or("nsh.json has no updater.github")?;
    let mut platforms = serde_json::Map::new();
    for (platform, end) in RELEASE_FILES {
        let name = format!("orbitdesk-{version}-{end}");
        let data = fs::read(dist.join(&name)).map_err(|e| format!("{}: {e}", dist.join(&name).display()))?;
        let url = format!("https://github.com/{repo}/releases/download/v{version}/{name}");
        platforms.insert(platform.into(), serde_json::json!({"url": url, "sha256": nsh_updater::sha256(&data), "size": data.len()}));
    }
    let manifest = serde_json::to_vec_pretty(&serde_json::json!({"id": id, "version": version, "platforms": platforms})).map_err(|e| e.to_string())?;
    let write = |name: &str, bytes: &[u8]| fs::write(dist.join(name), bytes).map_err(|e| format!("{name}: {e}"));
    write("latest.json", &manifest)?;
    // An app that knows a public key refuses a manifest without its signature.
    if let Some(public) = app["updater"]["publicKey"].as_str() {
        let secret = env::var("ORBITDESK_UPDATE_KEY").ok().filter(|k| !k.trim().is_empty());
        let secret = secret.ok_or("nsh.json names a publicKey: set ORBITDESK_UPDATE_KEY to its secret key")?;
        let signature = nsh_updater::sign(secret.trim(), &manifest).map_err(|e| e.to_string())?;
        nsh_updater::verify(public, &manifest, signature.as_bytes()).map_err(|e| format!("ORBITDESK_UPDATE_KEY doesn't match the publicKey: {e}"))?;
        write("latest.json.sig", signature.as_bytes())?;
    }
    println!("{}", dist.join("latest.json").display());
    Ok(())
}

#[cfg(test)]
mod tests {
    #[test]
    fn latest_json_is_what_the_app_reads() {
        let dist = super::scratch("latest-json-test").unwrap();
        for (_, end) in super::RELEASE_FILES {
            std::fs::write(dist.join(format!("orbitdesk-9.9.9-{end}")), end).unwrap();
        }
        super::latest_json("9.9.9", &dist).unwrap();
        let manifest = std::fs::read(dist.join("latest.json")).unwrap();
        let app = super::nsh_json().unwrap();
        let mut updater = app["updater"].clone();
        updater["id"] = app["id"].clone();
        updater["version"] = "0.1.0".into();
        let config = nsh_updater::Config::parse(&serde_json::to_vec(&updater).unwrap()).unwrap();
        // Signed only once nsh.json names a key.
        let signature = std::fs::read(dist.join("latest.json.sig")).ok();
        for (platform, end) in super::RELEASE_FILES {
            let found = config.check(&manifest, signature.as_deref(), platform).unwrap().unwrap();
            assert!(found.url.ends_with(&format!("/v9.9.9/orbitdesk-9.9.9-{end}")));
            assert_eq!(found.sha256.as_deref(), Some(nsh_updater::sha256(end.as_bytes()).as_str()));
            assert_eq!(found.size, Some(end.len() as u64));
        }
        let _ = std::fs::remove_dir_all(&dist);
    }

    #[test]
    fn the_linux_packages_name_what_is_opened_while_running() {
        let deb = super::deb_needs("libc6 (>= 2.34), libgtk-4-1");
        assert_eq!(deb, "Depends: libc6 (>= 2.34), libgtk-4-1, libegl1, libgles2, libgl1\nRecommends: libvulkan1");
        assert!(super::deb_needs("").starts_with("Depends: libegl1,"));
        let rpm = super::rpm_needs("()(64bit)");
        assert!(rpm.contains("Requires: libGLESv2.so.2()(64bit)\n") && rpm.contains("Requires: libEGL.so.1()(64bit)\n"), "{rpm}");
        assert!(rpm.ends_with("Recommends: libvulkan.so.1()(64bit)\n"), "{rpm}");
    }

    #[test]
    fn msi_source() {
        let w = super::wxs("1.2.3", std::path::Path::new("C:\\a&b\\orbitdesk.exe"), std::path::Path::new("LICENSE"), std::path::Path::new(super::FONT_LICENSE));
        assert!(w.contains(r#"Version="1.2.3""#) && w.contains("a&amp;b") && w.contains("BeVietnamPro-OFL.txt"));
        // A service that is there keeps its settings through an upgrade, by the
        // command line the registry has and none that msiexec was told.
        assert!(w.contains("service install [SERVICEWAS]") && w.contains(r"Services\Orbitdesk"));
        assert!(w.contains(r#"<SetProperty Id="SERVICEWAS" Value="" Before="AppSearch" Sequence="execute" />"#));
        assert!(w.contains("<InstallUISequence>\n      <AppSearch Suppress=\"yes\" />\n    </InstallUISequence>"));
        // The action that takes it never runs on a repair.
        assert!(w.contains(r#"<Custom Action="InstallService" After="InstallFiles" Condition="NOT Installed AND (SERVICE = &quot;1&quot; OR SERVICEWAS)" />"#));
        // Nothing restarts the computer unasked, and a repair can't be told to.
        assert!(w.contains(r#"<Property Id="REBOOT" Value="ReallySuppress" />"#));
        assert!(w.contains(r#"<SetProperty Id="REBOOT" Value="ReallySuppress" Before="InstallValidate" Sequence="execute" Condition="Installed AND NOT REMOVE~=&quot;ALL&quot;" />"#));
        // What an ordinary account may tell an install decides no more than whether.
        assert_eq!(w.matches(r#"Secure="yes""#).count(), 2);
        assert!(super::root().join(super::FONT_LICENSE).is_file());
        // Removing ends the program; an upgrade leaves it be.
        assert!(w.contains(r#"<Custom Action="CloseOrbitdesk" After="UninstallService" Condition="REMOVE~=&quot;ALL&quot; AND NOT UPGRADINGPRODUCTCODE" />"#));
    }

    #[test]
    fn package_scripts_are_whole() {
        for (_, what) in super::DEB_SCRIPTS.into_iter().chain(super::RPM_SCRIPTS) {
            let s = super::package_script(what);
            assert!(s.starts_with("#!/bin/sh\n") && s.ends_with("exit 0\n") && !s.contains('\r'));
            assert!(s.contains(what) && s.contains("remove_now()"));
        }
    }

    /// The package scripts on a made-up computer: its accounts, its service
    /// manager and the program are stand-ins in a folder.
    #[cfg(target_os = "linux")]
    #[test]
    fn package_scripts_look_after_the_services() {
        use std::os::unix::fs::PermissionsExt;
        use std::path::Path;
        use std::process::{Command, Stdio};

        let dir = std::fs::canonicalize(super::scratch("package-scripts-test").unwrap()).unwrap();
        let at = |p: &str| dir.join(p);
        let put = |p: &str, text: &str| {
            std::fs::create_dir_all(at(p).parent().unwrap()).unwrap();
            std::fs::write(at(p), text).unwrap();
        };
        let d = dir.display();
        let program = at("usr/bin/orbitdesk");
        let unit = |exe: &Path, user: &str| format!("[Service]\n{user}ExecStart=\"{}\" host --service\nRestart=always\n", exe.display());

        let stub = |name: &str, body: &str| {
            put(&format!("stubs/{name}"), &format!("#!/bin/sh\n{body}\n"));
            std::fs::set_permissions(at(&format!("stubs/{name}")), std::fs::Permissions::from_mode(0o755)).unwrap();
        };
        stub("getent", &format!("if [ -z \"$2\" ]; then cat {d}/passwd; else grep -E \"^[^:]*:x:$2:\" {d}/passwd; fi"));
        stub("systemctl", &format!("echo \"systemctl $*\" >>{d}/log"));
        stub("systemd-run", &format!("echo \"systemd-run $*\" >>{d}/log"));
        stub("runuser", &format!("echo \"as $2\" >>{d}/log\nshift 3\nexec \"$@\""));
        put("passwd", &format!("ann:x:1001:1001::{d}/home/ann:/bin/sh\nbob:x:1002:1002::{d}/home/bob:/bin/sh\n"));
        std::fs::create_dir_all(at("run/systemd/system")).unwrap();
        std::fs::create_dir_all(at("run/user/1001")).unwrap();
        // The system's service and Ann's run the package's program; Bob's runs
        // another copy.
        let lay_out = || {
            put("etc/systemd/system/orbitdesk.service", &unit(&program, "User=ann\n"));
            put("home/ann/.config/systemd/user/orbitdesk.service", &unit(&program, ""));
            put("home/ann/.config/systemd/user/default.target.wants/orbitdesk.service", "");
            put("home/bob/.config/systemd/user/orbitdesk.service", &unit(Path::new("/opt/Orbitdesk.AppImage"), ""));
            for who in ["ann", "bob"] {
                put(&format!("home/{who}/.config/orbitdesk/config.json"), "{}");
            }
            put("log", "");
        };
        let moved = |what: &str| {
            let mut s = super::package_script(what);
            for (from, to) in [
                ("PROGRAM=/usr/bin/orbitdesk\n", format!("PROGRAM={}\n", program.display())),
                ("SYSTEM_UNITS=/etc/systemd/system\n", format!("SYSTEM_UNITS={d}/etc/systemd/system\n")),
                ("RUN=/run\n", format!("RUN={d}/run\n")),
            ] {
                assert!(s.contains(from), "{from}");
                s = s.replace(from, &to);
            }
            put("script", &s);
            at("script")
        };
        let path = format!("{d}/stubs:{}", std::env::var("PATH").unwrap());
        let run = |what: &str, args: &[&str]| {
            let ok = Command::new("sh").arg(moved(what)).args(args).env("PATH", &path).status().unwrap();
            assert!(ok.success(), "{what}: {ok}");
            std::fs::read_to_string(at("log")).unwrap()
        };
        let script = |name: &str| super::DEB_SCRIPTS.iter().find(|s| s.0 == name).unwrap().1;
        let exists = |p: &str| at(p).exists();
        // The program, running: a shell under its name, waiting to be told more.
        std::fs::create_dir_all(program.parent().unwrap()).unwrap();
        std::fs::copy("/bin/sh", &program).unwrap();
        let start = || Command::new(&program).args(["-c", "read x"]).stdin(Stdio::piped()).spawn().unwrap();

        // An upgrade restarts what runs the program and ends nothing.
        lay_out();
        let mut running = start();
        let log = run(script("postinst"), &["configure", "0.1.2"]);
        assert!(log.contains("systemctl try-restart orbitdesk.service") && log.contains("systemctl --user try-restart orbitdesk.service"), "{log}");
        assert!(!log.contains("disable") && !log.contains("as bob\nsystemctl"), "{log}");
        assert!(running.try_wait().unwrap().is_none());
        // A first install and an upgrade's prerm do nothing.
        put("log", "");
        assert_eq!(run(script("postinst"), &["configure", ""]), "");
        assert_eq!(run(script("prerm"), &["upgrade", "0.3.0"]), "");

        // Removing stops and disables, takes the units away and ends the
        // program; settings stay, and so does the other copy's service.
        let log = run(script("prerm"), &["remove"]);
        assert!(log.contains("systemctl disable --now orbitdesk.service") && log.contains("systemctl --user disable --now orbitdesk.service"), "{log}");
        assert!(!exists("etc/systemd/system/orbitdesk.service"));
        assert!(!exists("home/ann/.config/systemd/user/orbitdesk.service") && !exists("home/ann/.config/systemd/user/default.target.wants/orbitdesk.service"));
        assert!(exists("home/bob/.config/systemd/user/orbitdesk.service"));
        assert!(exists("home/ann/.config/orbitdesk/config.json"));
        assert!(!running.wait().unwrap().success(), "the program was ended");

        // Purging takes the settings, but not those another copy uses.
        run(script("postrm"), &["purge"]);
        assert!(!exists("home/ann/.config/orbitdesk") && exists("home/bob/.config/orbitdesk/config.json"));

        // From one of the program's own sessions, nothing is ended until the
        // package manager is done: a unit of its own does it then.
        lay_out();
        let inside = format!("sh {} remove; :", moved(script("prerm")).display());
        let ok = Command::new(&program).args(["-c", &inside]).env("PATH", &path).status().unwrap();
        assert!(ok.success());
        let log = std::fs::read_to_string(at("log")).unwrap();
        assert!(log.contains("systemd-run --no-block --collect") && !log.contains("disable"), "{log}");
        assert!(exists("etc/systemd/system/orbitdesk.service"));
        let copy = std::fs::read_dir(at("run")).unwrap().flatten().map(|e| e.path()).find(|p| p.extension().is_some_and(|e| e == "sh")).unwrap();
        let ok = Command::new("sh").arg(&copy).args(["later", "999999999", "remove_now"]).env("PATH", &path).status().unwrap();
        assert!(ok.success() && !exists("etc/systemd/system/orbitdesk.service") && !copy.exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn reads_versions_from_cargo_lock() {
        assert!(super::locked_version("wasm-bindgen").unwrap().starts_with("0.2."));
        assert!(super::locked_version("no-such-package").is_err());
    }
}
