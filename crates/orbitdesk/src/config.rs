//! Local device config, stored as JSON in the user's config directory.

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{collections::BTreeMap, path::PathBuf, time::Duration};
use orbitdesk_proto::{
    book::{Book, BookEntry, BookOp},
    config::ProvisionConfig,
    crypto,
    msg::Permissions,
    options,
    rendezvous::Strategy,
};

#[derive(Clone, Serialize, Deserialize, PartialEq)]
pub struct Config {
    /// Base URL of the server, e.g. `ws://192.168.1.10:21800` or `wss://remote.example.com`.
    pub server: String,
    pub uuid: String,
    pub secret: String,
    pub keypair: crypto::KeyPair,
    /// Salt for password verifiers (sent in every challenge).
    pub salt: Vec<u8>,
    /// Verifier of the permanent password (unattended access), if set.
    #[serde(default)]
    pub permanent: Option<Vec<u8>>,
    /// Pinned host keys by ID (trust on first use).
    #[serde(default)]
    pub known_hosts: BTreeMap<String, String>,
    #[serde(default)]
    pub recent: Vec<String>,
    /// Last ID the server gave us (shown while offline).
    #[serde(default)]
    pub last_id: Option<String>,
    #[serde(default)]
    pub provision: ProvisionConfig,
    /// The key that signed the provisioning file (hex), pinned the first time:
    /// a file signed by another key is ignored.
    #[serde(default)]
    pub provision_key: Option<String>,
    /// How incoming sessions get in.
    #[serde(default)]
    pub accept: Accept,
    /// Light, dark, or follow the system.
    #[serde(default)]
    pub theme: ThemePref,
    /// What we know about computers we connected to, by ID.
    #[serde(default)]
    pub peers: BTreeMap<String, Peer>,
    /// The address book: IDs (or IP addresses) in the order they were added.
    #[serde(default)]
    pub book: Vec<String>,
    /// Address book tags, in the order they were made.
    #[serde(default)]
    pub tags: Vec<String>,
    /// Colors picked for address book tags (0xRRGGBB).
    #[serde(default)]
    pub tag_colors: Vec<(String, u32)>,
    /// Address book tag filter: a computer must have every picked tag
    /// (RustDesk's "Filter by intersection"), not just one of them.
    #[serde(default)]
    pub tag_and: bool,
    /// Image quality new sessions start with.
    #[serde(default)]
    pub quality: Quality,
    /// How the other computer sends its screen to this one.
    #[serde(default)]
    pub codec: CodecPref,
    /// The session toolbar hides itself when the mouse leaves it.
    #[serde(default)]
    pub toolbar_unpinned: bool,
    /// Let computers on the local network connect by IP address, without the server.
    #[serde(default)]
    pub direct_access: bool,
    #[serde(default = "default_direct_port")]
    pub direct_port: u16,
    /// Only these IP addresses and ranges may connect in (empty: anyone).
    #[serde(default)]
    pub ip_whitelist: Vec<String>,
    /// Ask for a note on each session this app ran, when it ends.
    #[serde(default)]
    pub ask_for_note: bool,
    /// Open each remote session in a window of its own instead of a tab.
    #[serde(default)]
    pub new_window: bool,
    /// Open each of the other computer's displays in a window of its own
    /// (RustDesk's "Show displays as individual windows").
    #[serde(default)]
    pub displays_in_windows: bool,
    /// Answer "who's there?" from other orbitdesk apps on the local network.
    #[serde(default = "yes")]
    pub lan_discovery: bool,
    /// Try a direct path through the routers (hole punching) before the relay.
    #[serde(default = "yes")]
    pub punch: bool,
    /// Device-login token for an account on the server (`orbitdesk login`).
    #[serde(default)]
    pub account_token: Option<String>,
    /// The account name it belongs to, shown while offline.
    #[serde(default)]
    pub account: Option<String>,
    /// Settings the server's admin set for this computer (its strategy),
    /// without the permanent password. They win over the settings above and
    /// are kept while the server can't be reached.
    #[serde(default)]
    pub managed: Strategy,
    /// The permanent password came from the strategy (and goes with it).
    #[serde(default)]
    pub permanent_managed: bool,
    /// Accounts whose "My address book" this computer's address book was
    /// already copied into (once per account).
    #[serde(default)]
    pub book_merged: Vec<String>,
    /// The app's language (RustDesk's "Language"), as a code such as `de`
    /// or `zh-CN`; empty follows the system.
    #[serde(default)]
    pub language: String,
    /// Home's 3D scene: moving, still or off.
    #[serde(default)]
    pub scene: SceneMode,
    /// The desktop portal's permission to share this screen again without
    /// asking (Wayland), when the portal gives one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub wayland_token: Option<String>,
    /// Which password lets people in (RustDesk's "Password verification
    /// method").
    #[serde(default)]
    pub verify: Verify,
    /// Length of the one-time password: 6, 8 or 10.
    #[serde(default = "six")]
    pub otp_len: u8,
    /// One-time passwords made of digits only.
    #[serde(default)]
    pub otp_digits: bool,
    /// Verifier of the PIN that unlocks Settings (salted with `salt`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub settings_pin: Option<Vec<u8>>,
    /// Close an incoming session after this many minutes with no mouse or
    /// keyboard from the other side (0: never).
    #[serde(default)]
    pub idle_minutes: u16,
    /// Only let people in while this app's window is open.
    #[serde(default)]
    pub only_window_open: bool,
    /// Linux: with no desktop running, let the person connecting sign in to
    /// an account here and start its desktop on a virtual display.
    #[serde(default)]
    pub linux_headless: bool,
    /// What people who connect may do here (RustDesk's Permissions:
    /// full access, screen share or custom).
    #[serde(default)]
    pub access_mode: AccessMode,
    /// The custom choice, used when `access_mode` is `Custom`.
    #[serde(default = "own_perms_default")]
    pub own_perms: Permissions,
    /// Tried first when connecting to a computer with no remembered
    /// password (RustDesk's "Default connection password").
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub default_password: String,
    /// Two-step check for incoming sessions: the authenticator secret
    /// (base32), set while it's on.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub two_factor: Option<String>,
    /// Time step of the last code accepted, so a code works only once.
    #[serde(default)]
    pub two_factor_step: u64,
    /// Devices that don't need a code for a while.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub trusted: Vec<TrustedDevice>,
    /// Reach the server and relays through this proxy.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub proxy: Option<ProxySetting>,
    /// Look for a newer release when the app starts.
    #[serde(default = "yes")]
    pub check_updates: bool,
    /// Install it without asking (an installed Windows app).
    #[serde(default)]
    pub auto_update: bool,
    /// The file these came from, as it was last read or written.
    #[serde(skip)]
    pub(crate) disk: OnDisk,
}

fn six() -> u8 {
    6
}

/// The permissions this computer gives people who connect, before the
/// server's control role and strategy.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum AccessMode {
    /// Everything.
    #[default]
    Full,
    /// Seeing the screen only.
    View,
    /// The ticked permissions.
    Custom,
}

impl AccessMode {
    pub const ALL: [AccessMode; 3] = [AccessMode::Full, AccessMode::View, AccessMode::Custom];
    pub fn label(self) -> &'static str {
        match self {
            AccessMode::Full => "Full access",
            AccessMode::View => "Screen share",
            AccessMode::Custom => "Custom",
        }
    }
}

/// RustDesk's defaults: everything on but changing this computer's settings.
pub fn own_perms_default() -> Permissions {
    Permissions { remote_config: false, ..Permissions::ALL }
}

/// RustDesk's option key for each of this computer's permissions.
pub const PERM_KEYS: [(&str, &str); 13] = [
    ("enable-keyboard", "input"),
    ("enable-clipboard", "clipboard"),
    ("enable-file-transfer", "file_transfer"),
    ("enable-camera", "camera"),
    ("enable-terminal", "terminal"),
    ("enable-audio", "audio"),
    ("enable-tunnel", "tunnel"),
    ("enable-remote-restart", "actions"),
    ("enable-record-session", "recording"),
    ("enable-block-input", "block_input"),
    ("allow-remote-config-modification", "remote_config"),
    ("enable-remote-printer", "printer"),
    ("enable-privacy-mode", "privacy"),
];

/// Which password lets an incoming session in.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Verify {
    /// The one-time password or the permanent one.
    #[default]
    Both,
    OneTime,
    Permanent,
}

impl Verify {
    pub const ALL: [Verify; 3] = [Verify::OneTime, Verify::Permanent, Verify::Both];
    pub fn label(self) -> &'static str {
        match self {
            Verify::OneTime => "Use one-time password",
            Verify::Permanent => "Use permanent password",
            Verify::Both => "Use both passwords",
        }
    }
    pub fn one_time(self) -> bool {
        self != Verify::Permanent
    }
    pub fn permanent(self) -> bool {
        self != Verify::OneTime
    }
}

fn default_direct_port() -> u16 {
    orbitdesk_proto::DEFAULT_DIRECT_PORT
}

fn yes() -> bool {
    true
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Quality {
    /// Lower quality, quicker to react.
    Fast,
    #[default]
    Balanced,
    Best,
}

impl Quality {
    pub const ALL: [Quality; 3] = [Quality::Best, Quality::Balanced, Quality::Fast];
    /// JPEG quality and frames per second.
    pub fn preset(self) -> (u8, u16) {
        match self {
            Quality::Fast => (35, 20),
            Quality::Balanced => (70, 30),
            Quality::Best => (90, 30),
        }
    }
    pub fn label(self) -> &'static str {
        match self {
            Quality::Best => "Good image quality",
            Quality::Balanced => "Balanced",
            Quality::Fast => "Optimize reaction time",
        }
    }
}

/// RustDesk's "Codec" choice: Auto picks H.264 (orbitdesk has no VP8, VP9 or
/// AV1 yet); JPEG tiles is what the web client and older apps use.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum CodecPref {
    #[default]
    Auto,
    H264,
    Jpeg,
}

impl CodecPref {
    pub const ALL: [CodecPref; 3] = [CodecPref::Auto, CodecPref::H264, CodecPref::Jpeg];
    pub fn label(self) -> &'static str {
        match self {
            CodecPref::Auto => "Auto",
            CodecPref::H264 => "H.264",
            CodecPref::Jpeg => "JPEG tiles",
        }
    }
    pub fn codec(self) -> orbitdesk_proto::msg::VideoCodec {
        match self {
            CodecPref::Auto | CodecPref::H264 => orbitdesk_proto::msg::VideoCodec::H264,
            CodecPref::Jpeg => orbitdesk_proto::msg::VideoCodec::Jpeg,
        }
    }
}

/// Home's 3D scene in the nsh interface.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SceneMode {
    #[default]
    Full,
    /// Drawn, but nothing moves.
    Still,
    /// No scene: the list.
    Off,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ThemePref {
    #[default]
    System,
    Light,
    Dark,
}

/// A computer shown on the home screen.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct Peer {
    #[serde(default)]
    pub alias: String,
    #[serde(default)]
    pub hostname: String,
    #[serde(default)]
    pub username: String,
    #[serde(default)]
    pub os: String,
    #[serde(default)]
    pub favorite: bool,
    /// Unix seconds of the last connection.
    #[serde(default)]
    pub last: u64,
    /// Network cards' MAC addresses, for Wake-on-LAN.
    #[serde(default)]
    pub macs: Vec<String>,
    /// Last address seen on the local network.
    #[serde(default)]
    pub lan_ip: String,
    /// Address book tags on this computer.
    #[serde(default)]
    pub tags: Vec<String>,
    /// How sessions to this computer look and behave (kept per computer).
    #[serde(default)]
    pub view: ViewOpts,
    /// Its password, remembered ("Remember password").
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub saved_pw: Option<SavedPassword>,
}

/// A remembered password: the verifier the other computer checks, made
/// with that computer's salt, so the password itself isn't stored.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SavedPassword {
    pub salt: Vec<u8>,
    pub verifier: Vec<u8>,
}

/// A SOCKS5 or HTTP proxy for the connection to the server, as in
/// RustDesk's network settings.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProxySetting {
    #[serde(default)]
    pub http: bool,
    /// `host:port`
    pub addr: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub user: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub pass: String,
}

impl ProxySetting {
    /// Read `socks5://user:pass@host:port`, `http://host:port` or a bare
    /// `host:port` (SOCKS5).
    pub fn parse(s: &str, user: &str, pass: &str) -> Option<Self> {
        let s = s.trim().trim_end_matches('/');
        let (http, rest) = match s.split_once("://") {
            Some(("http", r)) => (true, r),
            Some(("socks5" | "socks5h" | "socks", r)) => (false, r),
            Some(_) => return None,
            None => (false, s),
        };
        let (cred, addr) = rest.rsplit_once('@').map_or((None, rest), |(c, a)| (Some(c), a));
        let (port_ok, host_ok) = match addr.rsplit_once(':') {
            Some((h, p)) => (p.parse::<u16>().is_ok_and(|p| p > 0), !h.is_empty()),
            None => (false, false),
        };
        if !port_ok || !host_ok || addr.contains(char::is_whitespace) {
            return None;
        }
        let (u, p) = match cred.and_then(|c| c.split_once(':')) {
            Some((u, p)) => (u.to_string(), p.to_string()),
            None => (cred.unwrap_or(user).to_string(), pass.to_string()),
        };
        Some(Self { http, addr: addr.into(), user: if u.is_empty() { user.into() } else { u }, pass: if p.is_empty() { pass.into() } else { p } })
    }

    pub fn url(&self) -> String {
        format!("{}://{}", if self.http { "http" } else { "socks5" }, self.addr)
    }
}

/// How long a trusted device skips the two-step check, as in RustDesk.
pub const TRUST_DAYS: u64 = 90;

/// A device that passed the two-step check and asked to be trusted.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct TrustedDevice {
    /// Its Noise public key, hex: what proves it's the same device.
    pub key: String,
    pub name: String,
    #[serde(default)]
    pub id: Option<String>,
    /// Unix seconds when the trust ends.
    pub until: u64,
}

/// How the remote screen is fitted into the window.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ViewStyle {
    /// One remote pixel per screen pixel; the view follows the mouse.
    Original,
    /// Fit the window, but never larger than the original.
    Shrink,
    /// Fit the window, growing small screens too.
    #[default]
    Stretch,
    /// A size picked by percent (`ViewOpts::scale`); the view follows the mouse.
    Custom,
}

/// How a remote screen larger than the window is moved around.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ScrollStyle {
    /// The view follows the mouse.
    #[default]
    Auto,
    /// Scroll bars move the view.
    Bars,
}

/// How keys pressed here reach the other computer.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum KeyboardMode {
    /// Each key is pressed and released over there as here, with its
    /// modifiers (for shortcuts and games).
    Map,
    /// What is typed here is typed over there, as characters.
    #[default]
    Translate,
}

/// Display and input options of a session, remembered per computer.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ViewOpts {
    #[serde(default)]
    pub style: ViewStyle,
    #[serde(default)]
    pub show_remote_cursor: bool,
    #[serde(default)]
    pub quality_monitor: bool,
    #[serde(default)]
    pub reverse_wheel: bool,
    #[serde(default)]
    pub swap_buttons: bool,
    /// Watch only: send no mouse or keyboard input.
    #[serde(default)]
    pub view_only: bool,
    #[serde(default)]
    pub no_clipboard: bool,
    #[serde(default)]
    pub lock_after: bool,
    /// Custom scale in percent (10 to 1000; 0 means 100).
    #[serde(default)]
    pub scale: u16,
    #[serde(default)]
    pub scroll: ScrollStyle,
    /// Move the view, and switch displays, with the other computer's pointer.
    #[serde(default)]
    pub follow_cursor: bool,
    /// Switch to the display the window in front is on.
    #[serde(default)]
    pub follow_window: bool,
    /// Draw the other computer's pointer at the view's scale.
    #[serde(default)]
    pub zoom_cursor: bool,
    #[serde(default)]
    pub keyboard: KeyboardMode,
}

impl ViewOpts {
    /// Custom scale as a factor (1.0 is 100%).
    pub fn scale_factor(&self) -> f32 {
        if self.scale == 0 { 1.0 } else { self.scale.clamp(10, 1000) as f32 / 100.0 }
    }
}

/// How an incoming session is let in.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Accept {
    /// Only with the one-time or permanent password.
    Password,
    /// Only when the person here clicks Accept.
    Click,
    /// Either one.
    #[default]
    Both,
}

pub fn dir() -> PathBuf {
    if let Ok(d) = std::env::var("ORBITDESK_CONFIG_DIR") {
        return PathBuf::from(d);
    }
    // A test never touches the settings of the person who runs it.
    #[cfg(test)]
    return std::env::temp_dir().join(format!("orbitdesk-test-{}", std::process::id()));
    #[cfg(not(test))]
    dirs::config_dir().unwrap_or_else(|| PathBuf::from(".")).join("orbitdesk")
}

/// Write a new file that only this user can read (it holds the private key
/// and the server's secret): made with mode 0600 from the start on Unix,
/// never through a file or link already there.
pub(crate) fn write_private(path: &std::path::Path, data: &[u8]) -> Result<()> {
    write_private_for(path, data, None)
}

/// As [`write_private`], for the account that owns `like`.
fn write_private_for(path: &std::path::Path, data: &[u8], like: Option<&std::path::Path>) -> Result<()> {
    use std::io::Write;
    match std::fs::remove_file(path) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Err(e.into()),
        _ => {}
    }
    let mut o = std::fs::OpenOptions::new();
    o.write(true).create_new(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut o, 0o600);
    let mut f = o.open(path)?;
    #[cfg(unix)]
    {
        // The umask can only take bits away; make sure of the rest.
        use std::os::unix::fs::PermissionsExt;
        f.set_permissions(std::fs::Permissions::from_mode(0o600))?;
    }
    if let Some(like) = like {
        keep_owner(&f, like);
    }
    f.write_all(data)?;
    f.sync_all()?;
    Ok(())
}

fn path() -> PathBuf {
    dir().join("config.json")
}

/// The file a program's settings came from, and what it held: how the program
/// tells what another one (`orbitdesk set-password` while the app is open, say)
/// put there since.
#[derive(Clone, Default)]
pub(crate) struct OnDisk {
    file: Option<(PathBuf, Vec<u8>)>,
    /// What was taken over changed how the server is reached.
    moved: bool,
    /// See [`Config::shares`].
    shares: bool,
}

/// What another program's writing to the file came to.
#[derive(PartialEq)]
enum Taken {
    Nothing,
    Changes,
    /// Settings of another computer: none of them counts.
    Stranger,
}

/// Puts back into `merged` what the organization decides, as this program has it.
fn keep_rules(merged: &mut Value, mine: &Value) {
    let Some(out) = merged.as_object_mut() else { return };
    let managed_password = mine.get("permanent_managed") == Some(&Value::Bool(true));
    let mut rules = vec!["managed", "provision", "provision_key", "permanent_managed"];
    if managed_password {
        rules.push("permanent");
    }
    for key in rules {
        match mine.get(key) {
            Some(v) => out.insert(key.to_string(), v.clone()),
            None => out.remove(key),
        };
    }
}

/// Never a difference between two sets of settings.
impl PartialEq for OnDisk {
    fn eq(&self, _: &Self) -> bool {
        true
    }
}

/// The settings as the file should hold them: `base` is what it held when these
/// were last read or written, `mine` is what is here, `theirs` what it holds
/// now. What only they changed is theirs, what was changed here stays; of two
/// lists of computers or tags, what either added or removed counts.
fn merged(base: &Value, mine: &Value, theirs: &Value) -> Value {
    let mut out = merge_one(Some(base), Some(mine), Some(theirs)).unwrap_or_else(|| mine.clone());
    for list in ["book", "tags"] {
        let [b, m, t] = [base, mine, theirs].map(|v| v.get(list).and_then(Value::as_array));
        let (Some(b), Some(m), Some(t)) = (b, m, t) else { continue };
        let mut both: Vec<Value> = m.iter().filter(|x| !b.contains(x) || t.contains(x)).cloned().collect();
        for x in t {
            if !b.contains(x) && !both.contains(x) {
                both.push(x.clone());
            }
        }
        out[list] = Value::Array(both);
    }
    out
}

fn merge_one(base: Option<&Value>, mine: Option<&Value>, theirs: Option<&Value>) -> Option<Value> {
    if mine == base {
        return theirs.cloned();
    }
    if theirs == base {
        return mine.cloned();
    }
    // Both changed it: a computer's or a setting's parts are taken one by one.
    match (mine, theirs) {
        (Some(Value::Object(m)), Some(Value::Object(t))) => {
            let keys = m.keys().chain(t.keys().filter(|k| !m.contains_key(*k)));
            let part = |k: &String| merge_one(base.and_then(|b| b.get(k)), m.get(k), t.get(k)).map(|v| (k.clone(), v));
            Some(Value::Object(keys.filter_map(part).collect()))
        }
        _ => mine.cloned(),
    }
}

/// How long a program that has settings to write waits for another's turn with
/// the file, and one that only looks, which the window may be waiting for.
const TO_WRITE: Duration = Duration::from_secs(2);
const TO_READ: Duration = Duration::from_millis(100);

/// Held while the settings file is read and written, so that no two programs do
/// it at once. None where there is no lock to be had (a network drive without
/// them): the settings are used all the same.
fn lock(file: &std::path::Path, wait: Duration) -> Result<Option<std::fs::File>> {
    let path = file.with_extension("lock");
    if let Some(folder) = path.parent() {
        std::fs::create_dir_all(folder)?;
    }
    let held = match lock_file(&path) {
        Ok(held) => held,
        Err(e) => return Ok(without_lock(&path, &e)),
    };
    // Nobody holds it for longer than a read and a write, so one who does is
    // stuck: nothing waits for that one for good.
    let since = std::time::Instant::now();
    loop {
        match held.try_lock() {
            Ok(()) => return Ok(Some(held)),
            Err(std::fs::TryLockError::WouldBlock) if since.elapsed() < wait => std::thread::sleep(Duration::from_millis(4)),
            Err(std::fs::TryLockError::WouldBlock) => anyhow::bail!("another Orbitdesk program is holding the settings ({})", path.display()),
            Err(std::fs::TryLockError::Error(e)) => return Ok(without_lock(&path, &e)),
        }
    }
}

/// Said once: the settings are read over and over.
fn without_lock(path: &std::path::Path, why: &std::io::Error) -> Option<std::fs::File> {
    static SAID: std::sync::Once = std::sync::Once::new();
    SAID.call_once(|| tracing::warn!("no lock on the settings ({}), going on without: {why}", path.display()));
    None
}

/// A lock file that programs of two accounts may both use (a command run as
/// root beside a person's host): it goes to the folder's owner, and who can't
/// write it opens it for reading, which is enough to lock it.
fn lock_file(path: &std::path::Path) -> std::io::Result<std::fs::File> {
    let mut open = std::fs::OpenOptions::new();
    open.read(true).write(true);
    // Only what this made is given away: never what somebody else put there.
    if let Ok(file) = open.clone().create_new(true).open(path) {
        if let Some(folder) = path.parent() {
            keep_owner(&file, folder);
        }
        return Ok(file);
    }
    open.create(true).truncate(false).open(path).or_else(|_| std::fs::File::open(path))
}

/// A command run as root (`sudo orbitdesk set-password`) leaves what it makes to
/// the account that owns `like`, which could not read it otherwise. Done on the
/// open file, so that a link put at its name meanwhile gets nothing.
fn keep_owner(new: &std::fs::File, like: &std::path::Path) {
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        if let Ok(was) = std::fs::metadata(like) {
            // Nobody but root can do this, and nobody else needs to.
            let _ = std::os::unix::fs::fchown(new, Some(was.uid()), Some(was.gid()));
        }
    }
    #[cfg(not(unix))]
    let _ = (new, like);
}

/// Whether there are no settings yet, or no longer.
pub fn missing() -> bool {
    matches!(path().try_exists(), Ok(false))
}

/// Held by a program that takes over what is written to the settings while it
/// runs, so that a command can tell whether the one running is such a program.
pub struct Watching(#[allow(dead_code)] std::fs::File);

fn watch_path() -> PathBuf {
    dir().join("config.watch")
}

/// Says that this program is one of them, for as long as what is returned is kept.
pub fn watching() -> Option<Watching> {
    std::fs::create_dir_all(dir()).ok()?;
    let file = lock_file(&watch_path()).ok()?;
    file.try_lock_shared().ok()?;
    Some(Watching(file))
}

/// Whether one of them is running.
pub fn watched() -> bool {
    std::fs::File::open(watch_path()).is_ok_and(|f| matches!(f.try_lock(), Err(std::fs::TryLockError::WouldBlock)))
}

/// Provisioning found at start.
#[derive(Default)]
struct Found {
    cfg: ProvisionConfig,
    /// The key that signed it; `None` for a built-in config (trusted) and for
    /// unsigned sources (only their server address is used).
    key: Option<[u8; 32]>,
    /// Settings beyond the server address may be applied.
    trusted: bool,
    /// Where it came from, for the log.
    from: String,
}

/// Where a provisioning file may be: next to the program, or in a macOS
/// app's `Contents/Resources`.
fn provision_files() -> Vec<PathBuf> {
    let mut v = Vec::new();
    if let Ok(exe) = std::env::current_exe() {
        let exe = exe.canonicalize().unwrap_or(exe);
        if let Some(dir) = exe.parent() {
            v.push(dir.join("orbitdesk.cfg"));
            v.push(dir.join("../Resources/orbitdesk.cfg"));
        }
    }
    v
}

/// Provisioning from the custom client generator: built-in, a signed file, or
/// the program's name (which can only name a server).
fn provision() -> Found {
    if let Some(code) = option_env!("ORBITDESK_BUILTIN_CONFIG") {
        if let Some(c) = ProvisionConfig::from_code(code) {
            return Found { cfg: c, key: None, trusted: true, from: "built in".into() };
        }
    }
    for p in provision_files() {
        let Ok(s) = std::fs::read_to_string(&p) else { continue };
        match orbitdesk_proto::config::SignedProvision::open(&s) {
            Ok((cfg, key)) => return Found { cfg, key: Some(key), trusted: true, from: p.display().to_string() },
            Err(e) => {
                // An unsigned file may only point the app at a server.
                let server = ProvisionConfig::from_code(&s).or_else(|| serde_json::from_str::<ProvisionConfig>(&s).ok()).and_then(|c| c.server);
                match server {
                    Some(server) => {
                        return Found { cfg: ProvisionConfig { server: Some(server), ..Default::default() }, key: None, trusted: false, from: p.display().to_string() };
                    }
                    None => tracing::warn!("{}: {e}", p.display()),
                }
            }
        }
    }
    if let Ok(exe) = std::env::current_exe() {
        if let Some(c) = ProvisionConfig::from_exe_name(&exe.to_string_lossy()) {
            return Found { cfg: ProvisionConfig { server: c.server, ..Default::default() }, key: None, trusted: false, from: "the program's name".into() };
        }
    }
    Found::default()
}

/// Apply provisioning to the config. A signed file is taken only when its key
/// is the one pinned (or none is pinned yet: then it is pinned).
fn apply_provision(cfg: &mut Config, found: Found) -> Result<(), String> {
    if found.cfg == ProvisionConfig::default() {
        return Ok(());
    }
    if let Some(key) = found.key {
        let hex_key = hex::encode(key);
        match &cfg.provision_key {
            Some(k) if *k != hex_key => {
                return Err(format!(
                    "{}: signed by another server's key ({}, this app trusts {}); ignored",
                    found.from,
                    orbitdesk_proto::config::key_fingerprint(&key),
                    hex::decode(k).ok().and_then(|b| <[u8; 32]>::try_from(b).ok()).map(|b| orbitdesk_proto::config::key_fingerprint(&b)).unwrap_or_default()
                ));
            }
            Some(_) => {}
            None => cfg.provision_key = Some(hex_key),
        }
    }
    if !found.trusted {
        // Only the server address, and only until the app has a signed file.
        if cfg.provision_key.is_none() {
            if let Some(s) = found.cfg.server {
                cfg.server = s;
            }
        }
        return Ok(());
    }
    if found.cfg != cfg.provision {
        if let Some(s) = &found.cfg.server {
            cfg.server = s.clone();
        }
        if let Some(pw) = &found.cfg.permanent_password {
            cfg.set_permanent(Some(pw));
        }
        tracing::info!("provisioning from {}", found.from);
        // Defaults go in once, when the app takes this configuration.
        if found.cfg.defaults != cfg.provision.defaults {
            cfg.set_options(&found.cfg.defaults);
        }
        cfg.provision = found.cfg;
    }
    Ok(())
}

impl Config {
    pub fn load() -> Result<Self> {
        Self::load_at(path())
    }

    /// The settings kept in `file`.
    pub(crate) fn load_at(file: PathBuf) -> Result<Self> {
        let prov = provision();
        // Rather an app that started without its turn than none.
        let _held = lock(&file, TO_WRITE).unwrap_or_else(|e| {
            tracing::warn!("{e:#}");
            None
        });
        let read = match std::fs::read_to_string(&file) {
            Ok(s) => Some(s),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
            // Never replaced by new ones: the ID and the passwords would go.
            Err(e) => return Err(e).with_context(|| format!("can't read {}", file.display())),
        };
        let mut cfg = match &read {
            Some(s) => serde_json::from_str::<Config>(s)
                .with_context(|| format!("can't read the settings in {}: mend the file, or move it away to start anew", file.display()))?,
            None => Config {
                server: std::env::var("ORBITDESK_SERVER").unwrap_or_else(|_| format!("ws://127.0.0.1:{}", orbitdesk_proto::DEFAULT_HTTP_PORT)),
                uuid: uuid::Uuid::new_v4().to_string(),
                secret: crypto::random_token(),
                keypair: crypto::KeyPair::generate(),
                salt: crypto::random_bytes::<16>().to_vec(),
                permanent: None,
                known_hosts: BTreeMap::new(),
                recent: Vec::new(),
                theme: ThemePref::default(),
                peers: BTreeMap::new(),
                book: Vec::new(),
                tags: Vec::new(),
                tag_colors: Vec::new(),
                tag_and: false,
                quality: Quality::default(),
                codec: CodecPref::default(),
                toolbar_unpinned: false,
                last_id: None,
                provision: ProvisionConfig::default(),
                provision_key: None,
                accept: Accept::default(),
                direct_access: false,
                direct_port: orbitdesk_proto::DEFAULT_DIRECT_PORT,
                ip_whitelist: Vec::new(),
                ask_for_note: false,
                new_window: false,
                displays_in_windows: false,
                lan_discovery: true,
                punch: true,
                account_token: None,
                account: None,
                managed: Strategy::default(),
                permanent_managed: false,
                book_merged: Vec::new(),
                language: String::new(),
                scene: SceneMode::default(),
                wayland_token: None,
                verify: Verify::Both,
                otp_len: 6,
                otp_digits: false,
                settings_pin: None,
                idle_minutes: 0,
                only_window_open: false,
                linux_headless: false,
                access_mode: AccessMode::Full,
                own_perms: own_perms_default(),
                default_password: String::new(),
                two_factor: None,
                two_factor_step: 0,
                trusted: Vec::new(),
                proxy: None,
                check_updates: true,
                auto_update: false,
                disk: OnDisk::default(),
            },
        };
        cfg.disk = OnDisk { file: Some((file, read.unwrap_or_default().into_bytes())), ..Default::default() };
        if let Err(e) = apply_provision(&mut cfg, prov) {
            tracing::warn!("{e}");
        }
        cfg.apply_overrides();
        cfg.write()?;
        Ok(cfg)
    }

    /// What holds whatever the file says.
    fn apply_overrides(&mut self) {
        self.apply_fixed_options();
        if let Ok(s) = std::env::var("ORBITDESK_SERVER") {
            self.server = s;
        }
    }

    /// The server settings as one line to paste on another computer
    /// (Settings > Network > Export, `orbitdesk --config`).
    pub fn server_config_string(&self) -> String {
        use base64::Engine;
        // Only the server: the same form as a provisioning code, kept short.
        base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(serde_json::json!({ "server": self.server_base() }).to_string())
    }

    /// The server named by an exported line or a plain `ws://`/`wss://` address.
    /// Only the server is taken: other settings need a signed file.
    pub fn parse_server_config(s: &str) -> Option<String> {
        let s = s.trim();
        let server = if s.contains("://") { s.to_string() } else { ProvisionConfig::from_code(s)?.server? };
        let server = server.trim().trim_end_matches('/');
        let (scheme, rest) = server.split_once("://")?;
        let scheme = match scheme {
            "ws" | "http" => "ws",
            "wss" | "https" => "wss",
            _ => return None,
        };
        (!rest.is_empty() && !rest.contains(char::is_whitespace) && !rest.contains('/')).then(|| format!("{scheme}://{rest}"))
    }

    /// Where these settings are kept.
    fn file(&self) -> PathBuf {
        self.disk.file.as_ref().map_or_else(path, |(file, _)| file.clone())
    }

    /// Writes the settings, after taking over what another program wrote to the
    /// file meanwhile, so that neither's change is lost.
    pub fn save(&mut self) -> Result<()> {
        let _held = lock(&self.file(), TO_WRITE)?;
        self.take_over()?;
        self.write()
    }

    /// Writes the file. The caller holds its lock.
    fn write(&mut self) -> Result<()> {
        let p = self.file();
        if let Some(folder) = p.parent() {
            std::fs::create_dir_all(folder)?;
        }
        let tmp = p.with_extension("tmp");
        let bytes = serde_json::to_vec_pretty(self)?;
        // Whose the file was, or else whose the folder is.
        let like = if p.exists() { Some(p.as_path()) } else { p.parent() };
        write_private_for(&tmp, &bytes, like)?;
        std::fs::rename(tmp, &p)?;
        if let Some((_, seen)) = &mut self.disk.file {
            *seen = bytes;
        }
        Ok(())
    }

    /// Takes over what another program wrote to the file, without writing it.
    /// True when something here changed.
    pub fn reread(&mut self) -> bool {
        // Settings that came from no file have nothing to follow.
        if self.disk.file.is_none() {
            return false;
        }
        // Whoever is writing it now has not finished: the next time, then.
        let taken = lock(&self.file(), TO_READ).and_then(|_held| {
            let taken = self.take_over()?;
            if taken == Taken::Stranger && self.disk.shares {
                tracing::warn!("another computer's settings were put at {}: this one's go back", self.file().display());
                self.write()?;
            }
            Ok(taken)
        });
        match taken {
            Ok(taken) => taken == Taken::Changes,
            Err(e) => {
                tracing::debug!("reading config: {e:#}");
                false
            }
        }
    }

    /// Takes into these settings what another program wrote to the file since
    /// this one read or wrote it. What was changed here since then stays. The
    /// caller holds the file's lock.
    fn take_over(&mut self) -> Result<Taken> {
        let Some((file, seen)) = &self.disk.file else { return Ok(Taken::Nothing) };
        let now = match std::fs::read(file) {
            Ok(bytes) => bytes,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Taken::Nothing),
            // Never written over, then, what can't be read.
            Err(e) => return Err(e).with_context(|| format!("can't read {}", file.display())),
        };
        if now == *seen {
            return Ok(Taken::Nothing);
        }
        // What doesn't read as settings (half written by hand, say) doesn't count.
        let (Ok(base), Ok(theirs)) = (serde_json::from_slice::<Config>(seen), serde_json::from_slice::<Config>(&now)) else {
            return Ok(Taken::Nothing);
        };
        if !self.same_computer(&theirs) {
            return Ok(Taken::Stranger);
        }
        let file = file.clone();
        let mine = serde_json::to_value(&*self)?;
        let mut merged = merged(&serde_json::to_value(base)?, &mine, &serde_json::to_value(theirs)?);
        if self.disk.shares {
            keep_rules(&mut merged, &mine);
        }
        let mut taken = Taken::Nothing;
        if merged != mine {
            match serde_json::from_value::<Config>(merged) {
                Ok(mut new) => {
                    new.disk = std::mem::take(&mut self.disk);
                    let connected_by = self.connected_by();
                    *self = new;
                    self.apply_overrides();
                    self.disk.moved |= self.connected_by() != connected_by;
                    taken = Taken::Changes;
                    tracing::info!("settings taken over from {}", file.display());
                }
                Err(e) => tracing::warn!("settings written by another program don't fit these: {e}"),
            }
        }
        if let Some((_, seen)) = &mut self.disk.file {
            *seen = now;
        }
        Ok(taken)
    }

    /// Whether `other` is the same computer's: who it is was made once, with
    /// the settings. The salt too, without which the password never fits.
    fn same_computer(&self, other: &Config) -> bool {
        self.uuid == other.uuid && self.secret == other.secret && self.keypair == other.keypair && self.salt == other.salt
    }

    /// This program is the one that shares the computer. Its organization's
    /// rules come to it from the server, never from what the file says, and
    /// its settings go back into a file another computer's were put in.
    pub(crate) fn shares(&mut self) {
        self.disk.shares = true;
    }

    /// What the connection to the server is made with.
    pub(crate) fn connected_by(&self) -> (String, Option<ProxySetting>, Option<String>) {
        (self.server.clone(), self.proxy.clone(), self.account_token.clone())
    }

    /// Whether what was taken over from the file changed the server, the proxy
    /// or the account, since this was last asked.
    pub(crate) fn take_moved(&mut self) -> bool {
        std::mem::take(&mut self.disk.moved)
    }

    pub fn set_permanent(&mut self, pw: Option<&str>) {
        self.permanent = pw.filter(|p| !p.is_empty()).map(|p| crypto::password_verifier(&self.salt, p).to_vec());
    }

    pub fn remember_peer(&mut self, id: &str, info: Option<&orbitdesk_proto::msg::HostInfo>) {
        let p = self.peers.entry(id.to_string()).or_default();
        if let Some(i) = info {
            p.hostname = i.hostname.clone();
            p.username = i.username.clone();
            p.os = i.os.clone();
        }
        p.last = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
    }

    /// Put a computer in the address book (no-op if it's there already).
    pub fn book_add(&mut self, id: &str, alias: Option<&str>, tags: &[String]) {
        if !self.book.iter().any(|b| b == id) {
            self.book.push(id.to_string());
        }
        let p = self.peers.entry(id.to_string()).or_default();
        if let Some(a) = alias {
            p.alias = a.to_string();
        }
        for t in tags {
            if !self.tags.contains(t) {
                self.tags.push(t.clone());
            }
            if !p.tags.contains(t) {
                p.tags.push(t.clone());
            }
        }
    }

    /// Take a computer out of the address book. Its history stays.
    pub fn book_remove(&mut self, id: &str) {
        self.book.retain(|b| b != id);
        if let Some(p) = self.peers.get_mut(id) {
            p.tags.clear();
        }
    }

    pub fn tag_rename(&mut self, old: &str, new: &str) {
        let new = new.trim();
        if new.is_empty() || old == new {
            return;
        }
        if self.tags.iter().any(|t| t == new) {
            self.tags.retain(|t| t != old);
            self.tag_colors.retain(|(t, _)| t != old);
        } else if let Some(t) = self.tags.iter_mut().find(|t| *t == old) {
            *t = new.to_string();
            if let Some((t, _)) = self.tag_colors.iter_mut().find(|(t, _)| t == old) {
                *t = new.to_string();
            }
        }
        for p in self.peers.values_mut() {
            if p.tags.iter().any(|t| t == old) {
                p.tags.retain(|t| t != old);
                if !p.tags.iter().any(|t| t == new) {
                    p.tags.push(new.to_string());
                }
            }
        }
    }

    pub fn tag_remove(&mut self, tag: &str) {
        self.tags.retain(|t| t != tag);
        self.tag_colors.retain(|(t, _)| t != tag);
        for p in self.peers.values_mut() {
            p.tags.retain(|t| t != tag);
        }
    }

    pub fn add_recent(&mut self, id: &str) {
        self.recent.retain(|r| r != id);
        self.recent.insert(0, id.to_string());
        self.recent.truncate(12);
    }

    // --- managed settings (strategies) ---------------------------------------------

    /// Apply the strategy the server sent. The permanent password becomes a
    /// verifier at once and is not kept. Returns whether anything changed.
    pub fn apply_strategy(&mut self, mut s: Strategy) -> bool {
        let pw = s.permanent_password.take();
        let mut changed = self.managed != s;
        match pw {
            Some(p) => {
                let v = crypto::password_verifier(&self.salt, &p).to_vec();
                if self.permanent.as_deref() != Some(v.as_slice()) || !self.permanent_managed {
                    self.permanent = Some(v);
                    self.permanent_managed = true;
                    changed = true;
                }
            }
            None if self.permanent_managed => {
                self.permanent = None;
                self.permanent_managed = false;
                changed = true;
            }
            None => {}
        }
        self.managed = s;
        self.apply_fixed_options() || changed
    }

    // --- RustDesk's option keys (custom client and strategy) ---------------------

    /// An option set above the user: the custom client's override, else the
    /// strategy's. Settings it names can't be changed here.
    pub fn option_fixed(&self, key: &str) -> Option<&str> {
        self.provision.overrides.get(key).or_else(|| self.managed.options.as_ref().and_then(|o| o.get(key))).map(String::as_str)
    }

    /// A `hide-*` or `disable-*` flag: override, strategy, then default.
    pub fn flag(&self, key: &str) -> bool {
        self.option_fixed(key).or_else(|| self.provision.defaults.get(key).map(String::as_str)).is_some_and(options::is_yes)
    }

    /// A text option from any layer (override, strategy, default).
    fn text_option(&self, key: &str) -> Option<&str> {
        self.option_fixed(key).or_else(|| self.provision.defaults.get(key).map(String::as_str)).filter(|v| !v.trim().is_empty())
    }

    /// The computer name this app reports (`preset-device-name`, else the
    /// system's).
    pub fn device_name(&self) -> String {
        self.text_option("preset-device-name").map(String::from).unwrap_or_else(|| whoami::fallible::hostname().unwrap_or_else(|_| "computer".into()))
    }

    /// The user name this app reports (`preset-device-username`, else the
    /// logged-in user's).
    pub fn device_username(&self) -> String {
        self.text_option("preset-device-username").map(String::from).unwrap_or_else(whoami::username)
    }

    /// The options set above the user, for the "managed" card.
    pub fn fixed_options(&self) -> options::Options {
        let mut o = self.managed.options.clone().unwrap_or_default();
        o.extend(self.provision.overrides.iter().map(|(k, v)| (k.clone(), v.clone())));
        o
    }

    /// Put one option onto the setting it stands for (keys that aren't
    /// settings, like the flags, are read where they're used).
    fn set_option(&mut self, key: &str, v: &str, layer: &options::Options) {
        let yes = options::is_yes(v);
        let num = v.trim().parse::<u16>().ok();
        match key {
            "verification-method" => {
                self.verify = match v {
                    "use-temporary-password" => Verify::OneTime,
                    "use-permanent-password" => Verify::Permanent,
                    _ => Verify::Both,
                }
            }
            "temporary-password-length" => {
                if let Some(n @ (6 | 8 | 10)) = num {
                    self.otp_len = n as u8;
                }
            }
            "approve-mode" => {
                self.accept = match v {
                    "password" => Accept::Password,
                    "click" => Accept::Click,
                    _ => Accept::Both,
                }
            }
            "enable-lan-discovery" => self.lan_discovery = yes,
            "direct-server" => self.direct_access = yes,
            "direct-access-port" => {
                if let Some(n) = num.filter(|n| *n > 0) {
                    self.direct_port = n;
                }
            }
            "whitelist" => self.ip_whitelist = v.split([',', ';', ' ']).map(str::trim).filter(|s| !s.is_empty()).map(String::from).collect(),
            "enable-udp-punch" => self.punch = yes,
            "proxy-url" => {
                let get = |k: &str| layer.get(k).map(String::as_str).unwrap_or_default();
                self.proxy = if v.trim().is_empty() { None } else { ProxySetting::parse(v, get("proxy-username"), get("proxy-password")) };
            }
            "default-connect-password" => self.default_password = v.to_string(),
            "allow-auto-disconnect" => {
                self.idle_minutes = match (yes, self.idle_minutes) {
                    (false, _) => 0,
                    (true, 0) => 10,
                    (true, m) => m,
                }
            }
            "auto-disconnect-timeout" => {
                if let Some(n) = num.filter(|n| *n > 0) {
                    if self.idle_minutes > 0 || layer.get("allow-auto-disconnect").is_some_and(|v| options::is_yes(v)) {
                        self.idle_minutes = n;
                    }
                }
            }
            "allow-only-conn-window-open" => self.only_window_open = yes,
            "allow-linux-headless" => self.linux_headless = yes,
            "theme" => {
                self.theme = match v {
                    "light" => ThemePref::Light,
                    "dark" => ThemePref::Dark,
                    _ => ThemePref::System,
                }
            }
            "lang" => {
                if v.is_empty() || crate::i18n::LANGS.iter().any(|l| l.code == v) {
                    self.language = v.to_string();
                }
            }
            "enable-check-update" => self.check_updates = yes,
            "allow-auto-update" => self.auto_update = yes,
            "image-quality" => {
                self.quality = match v {
                    "best" => Quality::Best,
                    "low" => Quality::Fast,
                    _ => Quality::Balanced,
                }
            }
            "codec-preference" => self.codec = if v == "h264" { CodecPref::H264 } else { CodecPref::Auto },
            "enable-open-new-connections-in-tabs" => self.new_window = !yes,
            "access-mode" => {
                self.access_mode = match v {
                    "view" => AccessMode::View,
                    "custom" => AccessMode::Custom,
                    _ => AccessMode::Full,
                }
            }
            k => {
                if let Some((_, field)) = PERM_KEYS.iter().find(|(name, _)| *name == k) {
                    self.own_perms.set(field, yes);
                }
            }
        }
    }

    fn set_options(&mut self, layer: &options::Options) {
        for (k, v) in layer {
            self.set_option(k, v, layer);
        }
    }

    /// Bring the settings in line with the strategy's options and then the
    /// custom client's overrides, which win. Done at start, when a strategy
    /// arrives and after every change here, so a fixed setting can't be
    /// changed. Returns whether anything changed.
    pub fn apply_fixed_options(&mut self) -> bool {
        if self.managed.options.as_ref().is_none_or(|o| o.is_empty()) && self.provision.overrides.is_empty() {
            return false;
        }
        let before = serde_json::to_value(&*self).ok();
        if let Some(o) = self.managed.options.clone() {
            self.set_options(&o);
        }
        let o = self.provision.overrides.clone();
        self.set_options(&o);
        serde_json::to_value(&*self).ok() != before
    }

    /// Anything is set by the server.
    pub fn is_managed(&self) -> bool {
        !self.managed.is_empty() || self.permanent_managed || self.provision.lock_settings || !self.provision.overrides.is_empty()
    }

    /// Settings can't be changed here (the strategy locks them).
    pub fn locked(&self) -> bool {
        self.managed.lock_settings == Some(true) || self.provision.lock_settings || self.provision.hide_settings || self.flag("disable-settings")
    }

    /// Settings can't be changed from the command line: locked, unless the
    /// custom client lets the command line through.
    pub fn cli_locked(&self) -> bool {
        self.locked() && !self.flag("allow-command-line-settings-when-settings-disabled")
    }

    /// A custom client set to incoming only can't connect to others.
    pub fn outgoing_allowed(&self) -> bool {
        !self.provision.host_only
    }

    /// A custom client set to outgoing only: no ID and password to share.
    pub fn outgoing_only(&self) -> bool {
        self.provision.outgoing_only
    }

    /// A custom client without a Settings page.
    pub fn settings_hidden(&self) -> bool {
        self.provision.hide_settings || self.flag("disable-settings")
    }

    pub fn accept_mode(&self) -> Accept {
        match self.managed.accept_mode.as_deref() {
            Some("password") => Accept::Password,
            Some("approve") => Accept::Click,
            Some("both") => Accept::Both,
            _ => self.accept,
        }
    }

    pub fn incoming_allowed(&self) -> bool {
        self.managed.allow_incoming != Some(false) && !self.provision.outgoing_only
    }

    /// The whitelist in force: the strategy's when it sets one.
    pub fn ip_whitelist(&self) -> &[String] {
        self.managed.ip_whitelist.as_deref().unwrap_or(&self.ip_whitelist)
    }

    /// Ask for a note when a session ends (the strategy wins).
    pub fn ask_for_note(&self) -> bool {
        self.managed.ask_for_note.unwrap_or(self.ask_for_note)
    }

    /// `ip` may connect in (always, while the whitelist is empty).
    pub fn ip_allowed(&self, ip: &str) -> bool {
        orbitdesk_proto::ipmatch::allowed(self.ip_whitelist(), ip)
    }

    /// The LAN listener is on.
    /// Hole punching, unless turned off here or by the admin's strategy
    /// (relay only).
    pub fn punch_on(&self) -> bool {
        self.punch && self.managed.allow_direct != Some(false)
    }

    pub fn direct_on(&self) -> bool {
        self.incoming_allowed() && self.direct_access && self.managed.allow_direct != Some(false)
    }

    pub fn require_login(&self) -> bool {
        self.managed.require_login == Some(true)
    }

    pub fn always_notify(&self) -> bool {
        self.managed.always_notify == Some(true)
    }

    /// What this computer's own permission settings give (the control role
    /// may turn more on, and the strategy and role may take some away).
    pub fn local_perms(&self) -> Permissions {
        match self.access_mode {
            AccessMode::Full => Permissions::ALL,
            AccessMode::View => Permissions { view: true, ..Permissions::NONE },
            AccessMode::Custom => Permissions { view: true, ..self.own_perms },
        }
    }

    /// What controllers may do at most on this computer.
    pub fn host_perms(&self) -> Permissions {
        let mut p = self.managed.perms.unwrap_or(Permissions::ALL);
        if self.managed.allow_privacy == Some(false) {
            p.privacy = false;
        }
        p
    }

    /// The strategy asks this computer to record its incoming sessions.
    pub fn record_incoming(&self) -> bool {
        self.managed.record_incoming == Some(true)
    }

    /// Length of the one-time password (0: none).
    /// Set or remove the PIN that unlocks the security settings.
    pub fn set_pin(&mut self, pin: Option<&str>) {
        self.settings_pin = pin.map(|p| crypto::password_verifier(&self.salt, p.trim()).to_vec());
    }

    /// The PIN unlocks the security settings (or none is set).
    pub fn pin_ok(&self, pin: &str) -> bool {
        match &self.settings_pin {
            None => true,
            Some(v) => crypto::ct_eq(v, &crypto::password_verifier(&self.salt, pin.trim())),
        }
    }

    /// The proxy for the transport layer, if one is set.
    pub fn proxy(&self) -> Option<orbitdesk_proto::transport::Proxy> {
        self.proxy.as_ref().map(|p| orbitdesk_proto::transport::Proxy {
            kind: if p.http { orbitdesk_proto::transport::ProxyKind::Http } else { orbitdesk_proto::transport::ProxyKind::Socks5 },
            addr: p.addr.clone(),
            user: p.user.clone(),
            pass: p.pass.clone(),
        })
    }

    /// The device with this key needn't give a code.
    pub fn is_trusted(&self, key: &[u8], now: u64) -> bool {
        let key = hex::encode(key);
        self.trusted.iter().any(|t| t.key == key && t.until > now)
    }

    /// Trust a device for [`TRUST_DAYS`], replacing an earlier entry and
    /// dropping the ones that ran out.
    pub fn trust(&mut self, key: &[u8], name: &str, id: Option<&str>, now: u64) {
        let key = hex::encode(key);
        self.trusted.retain(|t| t.key != key && t.until > now);
        self.trusted.push(TrustedDevice { key, name: name.into(), id: id.map(Into::into), until: now + TRUST_DAYS * 86_400 });
    }

    /// The one-time password's length: the strategy's when it sets one
    /// (0 turns one-time passwords off), else this computer's choice.
    /// "Use permanent password" turns it off too.
    pub fn otp_length(&self) -> usize {
        if let Some(n) = self.managed.otp_length {
            return usize::from(n);
        }
        if !self.verify.one_time() {
            return 0;
        }
        match self.otp_len {
            8 | 10 => usize::from(self.otp_len),
            _ => 6,
        }
    }

    /// Highest image quality and frame rate a session may ask for. A
    /// strategy's max_fps replaces the default ceiling, higher or lower.
    pub fn quality_cap(&self) -> (u8, u16) {
        (self.managed.max_quality.unwrap_or(100), self.managed.max_fps.unwrap_or(DEFAULT_MAX_FPS))
    }

    // --- the address book as a `Book` ----------------------------------------------

    /// This computer's own address book in the server's shape (no notes here).
    pub fn local_book(&self) -> Book {
        Book {
            tags: self.tags.clone(),
            entries: self
                .book
                .iter()
                .map(|id| {
                    let p = self.peers.get(id).cloned().unwrap_or_default();
                    BookEntry { id: id.clone(), alias: p.alias, tags: p.tags, ..Default::default() }
                })
                .collect(),
            colors: self.tag_colors.clone(),
            ..Default::default()
        }
    }

    /// Change this computer's own address book like a server book.
    pub fn apply_local(&mut self, op: &BookOp) {
        match op {
            BookOp::Upsert(e) => {
                let Some(id) = orbitdesk_proto::book::entry_id(&e.id) else { return };
                self.book_add(&id, Some(e.alias.trim()), &[]);
                if let Some(p) = self.peers.get_mut(&id) {
                    p.tags.clear();
                }
                self.book_add(&id, None, &e.tags);
            }
            BookOp::Remove(id) => self.book_remove(id),
            BookOp::AddTag(t) => {
                let t = t.trim();
                if !t.is_empty() && !self.tags.iter().any(|x| x == t) {
                    self.tags.push(t.to_string());
                }
            }
            BookOp::RenameTag { from, to } => self.tag_rename(from, to),
            BookOp::RemoveTag(t) => self.tag_remove(t),
            BookOp::SetTagColor { tag, color } => {
                self.tag_colors.retain(|(t, _)| t != tag);
                if let Some(c) = color.filter(|_| self.tags.contains(tag)) {
                    self.tag_colors.push((tag.clone(), c & 0xff_ffff));
                }
            }
        }
    }

    /// Normalised server base URL (`ws://` or `wss://`, no trailing slash).
    pub fn server_base(&self) -> String {
        let s = self.server.trim().trim_end_matches('/');
        if s.starts_with("ws://") || s.starts_with("wss://") {
            s.to_string()
        } else if let Some(r) = s.strip_prefix("https://") {
            format!("wss://{r}")
        } else if let Some(r) = s.strip_prefix("http://") {
            format!("ws://{r}")
        } else if s.contains(':') {
            format!("ws://{s}")
        } else {
            format!("wss://{s}")
        }
    }
}

#[cfg(test)]
mod book_tests {
    use super::*;

    #[cfg(unix)]
    #[test]
    fn the_settings_file_is_private_from_the_start() {
        use std::os::unix::fs::{MetadataExt, PermissionsExt};
        let dir = std::env::temp_dir().join(format!("orbitdesk-cfg-private-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let f = dir.join("config.tmp");
        // A file left there, open to everyone, is replaced, not reused.
        std::fs::write(&f, b"old").unwrap();
        std::fs::set_permissions(&f, std::fs::Permissions::from_mode(0o666)).unwrap();
        write_private(&f, b"secret").unwrap();
        assert_eq!(std::fs::metadata(&f).unwrap().mode() & 0o777, 0o600);
        assert_eq!(std::fs::read(&f).unwrap(), b"secret");
        // A link there is replaced too, its target left alone.
        let target = dir.join("target");
        std::fs::write(&target, b"keep").unwrap();
        std::fs::remove_file(&f).unwrap();
        std::os::unix::fs::symlink(&target, &f).unwrap();
        write_private(&f, b"secret").unwrap();
        assert_eq!(std::fs::read(&target).unwrap(), b"keep");
        assert!(std::fs::symlink_metadata(&f).unwrap().file_type().is_file());
        let _ = std::fs::remove_dir_all(&dir);
    }

    fn cfg() -> Config {
        serde_json::from_value(serde_json::json!({
            "server": "ws://x", "uuid": "u", "secret": "s",
            "keypair": crypto::KeyPair::generate(), "salt": [1, 2]
        }))
        .unwrap()
    }

    #[test]
    fn book_and_tags() {
        let mut c = cfg();
        c.book_add("123456789", Some("Office"), &["work".into()]);
        c.book_add("192.168.1.5", None, &["work".into(), "home".into()]);
        c.book_add("123456789", None, &[]);
        assert_eq!(c.book, ["123456789", "192.168.1.5"]);
        assert_eq!(c.tags, ["work", "home"]);
        assert_eq!(c.peers["123456789"].alias, "Office");

        c.tag_rename("work", "office");
        assert_eq!(c.tags, ["office", "home"]);
        assert_eq!(c.peers["192.168.1.5"].tags, ["home", "office"]);
        // Renaming onto an existing tag merges them.
        c.tag_rename("office", "home");
        assert_eq!(c.tags, ["home"]);
        assert_eq!(c.peers["192.168.1.5"].tags, ["home"]);
        assert_eq!(c.peers["123456789"].tags, ["home"]);

        c.tag_remove("home");
        assert!(c.tags.is_empty() && c.peers["123456789"].tags.is_empty());
        c.book_remove("123456789");
        assert_eq!(c.book, ["192.168.1.5"]);
        assert_eq!(c.peers["123456789"].alias, "Office");

        // The same changes through the server's operations.
        c.apply_local(&BookOp::Upsert(BookEntry { id: "111 222 333".into(), alias: "Lab".into(), tags: vec!["x".into()], ..Default::default() }));
        c.apply_local(&BookOp::RenameTag { from: "x".into(), to: "y".into() });
        let b = c.local_book();
        assert_eq!(b.tags, ["y"]);
        assert_eq!(b.entries.iter().map(|e| e.id.as_str()).collect::<Vec<_>>(), ["192.168.1.5", "111222333"]);
        assert_eq!(b.entry("111222333").unwrap().alias, "Lab");
        c.apply_local(&BookOp::Remove("111222333".into()));
        assert_eq!(c.book, ["192.168.1.5"]);
    }

    #[test]
    fn ip_whitelist() {
        let mut c = cfg();
        assert!(c.ip_allowed("8.8.8.8"));
        c.ip_whitelist = vec!["192.168.1.0/24".into()];
        assert!(c.ip_allowed("192.168.1.9") && c.ip_allowed("::ffff:192.168.1.9") && !c.ip_allowed("8.8.8.8"));
        // The strategy's list wins; an empty one turns the whitelist off.
        c.apply_strategy(Strategy { ip_whitelist: Some(vec!["8.8.8.8".into()]), ..Default::default() });
        assert!(c.ip_allowed("8.8.8.8") && !c.ip_allowed("192.168.1.9"));
        c.apply_strategy(Strategy { ip_whitelist: Some(vec![]), ..Default::default() });
        assert!(c.ip_allowed("192.168.1.9") && c.ip_allowed("1.1.1.1"));
    }

    #[test]
    fn option_layers() {
        let o = |s: &str| options::parse(s).unwrap();
        let mut c = cfg();
        // Defaults go in once, when the configuration is taken.
        let found = Found {
            cfg: ProvisionConfig {
                server: Some("wss://x.example".into()),
                defaults: o("theme=dark\nhide-tray=Y\nenable-lan-discovery=N"),
                overrides: o("temporary-password-length=10\nproxy-url=socks5://p.example:1080\nproxy-username=u\nproxy-password=pw"),
                ..Default::default()
            },
            key: None,
            trusted: true,
            from: "test".into(),
        };
        apply_provision(&mut c, found).unwrap();
        c.apply_fixed_options();
        assert_eq!((c.theme, c.lan_discovery, c.otp_len), (ThemePref::Dark, false, 10));
        let p = c.proxy.clone().unwrap();
        assert_eq!((p.addr.as_str(), p.user.as_str(), p.pass.as_str(), p.http), ("p.example:1080", "u", "pw", false));
        assert!(c.flag("hide-tray") && !c.flag("disable-ab"));
        // The user can change a default but not an override.
        c.theme = ThemePref::Light;
        c.otp_len = 6;
        c.apply_fixed_options();
        assert_eq!((c.theme, c.otp_len), (ThemePref::Light, 10));
        // A strategy sits between the override and the user.
        assert!(c.apply_strategy(Strategy { options: Some(o("temporary-password-length=6\nhide-tray=N\ndirect-server=Y\ndisable-ab=Y")), ..Default::default() }));
        assert_eq!(c.otp_len, 10, "the override wins over the strategy");
        assert!(c.direct_access && !c.flag("hide-tray") && c.flag("disable-ab"));
        assert_eq!(c.option_fixed("hide-tray"), Some("N"));
        assert!(c.is_managed());
    }

    #[test]
    fn strategies() {
        let mut c = cfg();
        assert!(!c.is_managed() && c.accept_mode() == Accept::Both && c.otp_length() == 6);
        c.direct_access = true;
        let strategy_pw = crypto::random_password(14);
        let s = Strategy {
            accept_mode: Some("approve".into()),
            permanent_password: Some(strategy_pw.clone()),
            allow_direct: Some(false),
            otp_length: Some(0),
            perms: Some(Permissions { file_transfer: false, ..Permissions::ALL }),
            ..Default::default()
        };
        assert!(c.apply_strategy(s.clone()));
        assert!(!c.apply_strategy(s.clone()), "the same strategy again changes nothing");
        assert!(c.is_managed() && c.permanent_managed);
        assert_eq!(c.accept_mode(), Accept::Click);
        assert!(!c.direct_on() && c.otp_length() == 0 && !c.host_perms().file_transfer);
        assert!(c.managed.permanent_password.is_none(), "the password itself is not kept");
        assert_eq!(c.permanent.as_deref(), Some(crypto::password_verifier(&c.salt, &strategy_pw).as_slice()));
        // Incoming off also closes the LAN listener.
        assert!(c.apply_strategy(Strategy { allow_incoming: Some(false), allow_direct: Some(true), ..Default::default() }));
        assert!(!c.direct_on() && !c.incoming_allowed());
        let mut o = cfg();
        o.provision.outgoing_only = true;
        assert!(!o.incoming_allowed() && o.outgoing_allowed());
        o.provision = ProvisionConfig { host_only: true, ..Default::default() };
        assert!(o.incoming_allowed() && !o.outgoing_allowed());
        // The strategy's password goes when the strategy drops it.
        assert!(c.permanent.is_none() && !c.permanent_managed);
        // A password set here survives an empty strategy.
        c.set_permanent(Some(&crypto::random_password(12)));
        assert!(c.apply_strategy(Strategy::default()));
        assert!(c.permanent.is_some() && !c.is_managed() && c.direct_on());
    }

    #[test]
    fn security_options() {
        let mut c = cfg();
        assert_eq!(c.otp_length(), 6);
        c.otp_len = 10;
        assert_eq!(c.otp_length(), 10);
        c.otp_len = 7;
        assert_eq!(c.otp_length(), 6, "only 6, 8 or 10");
        c.otp_len = 8;
        c.verify = Verify::Permanent;
        assert_eq!(c.otp_length(), 0, "permanent only: no one-time password");
        c.verify = Verify::OneTime;
        assert!(c.apply_strategy(Strategy { otp_length: Some(10), ..Default::default() }));
        assert_eq!(c.otp_length(), 10, "the strategy's length wins");
        let pin = orbitdesk_proto::crypto::random_digits(4);
        let other = format!("{pin}0");
        assert!(c.pin_ok(&other), "no PIN set");
        c.set_pin(Some(&pin));
        assert!(c.pin_ok(&format!(" {pin} ")) && !c.pin_ok(&other));
        c.set_pin(None);
        assert!(c.settings_pin.is_none());
        let d = orbitdesk_proto::crypto::random_digits(10);
        assert!(d.len() == 10 && d.bytes().all(|b| b.is_ascii_digit()));
    }

    #[test]
    fn server_config_lines() {
        let mut c: Config = serde_json::from_value(serde_json::json!({"server":"wss://r.example.com/","uuid":"u","secret":"s","keypair":crypto::KeyPair::generate(),"salt":[]})).unwrap();
        let line = c.server_config_string();
        assert_eq!(Config::parse_server_config(&line).as_deref(), Some("wss://r.example.com"));
        assert_eq!(Config::parse_server_config(" ws://10.0.0.2:21800 ").as_deref(), Some("ws://10.0.0.2:21800"));
        assert_eq!(Config::parse_server_config("https://r.example.com/").as_deref(), Some("wss://r.example.com"));
        for bad in ["", "ftp://x", "wss://", "wss://h/path", "not a code", "wss://a b"] {
            assert_eq!(Config::parse_server_config(bad), None, "{bad}");
        }
        c.server = "ws://h:1".into();
        assert!(Config::parse_server_config(&c.server_config_string()).is_some());
    }

    #[test]
    fn proxy_addresses() {
        let p = ProxySetting::parse("socks5://me:pw@10.0.0.1:1080", "", "").unwrap();
        assert_eq!((p.http, p.addr.as_str(), p.user.as_str(), p.pass.as_str()), (false, "10.0.0.1:1080", "me", "pw"));
        let p = ProxySetting::parse("http://proxy.lan:3128/", "u", "p").unwrap();
        assert_eq!((p.http, p.addr.as_str(), p.user.as_str(), p.pass.as_str()), (true, "proxy.lan:3128", "u", "p"));
        assert_eq!(ProxySetting::parse("127.0.0.1:9050", "", "").unwrap().url(), "socks5://127.0.0.1:9050");
        assert!(ProxySetting::parse("ftp://x:1", "", "").is_none());
        assert!(ProxySetting::parse("host", "", "").is_none());
        assert!(ProxySetting::parse("host:0", "", "").is_none());
    }

    #[test]
    fn trusted_devices_expire() {
        let mut c = cfg();
        let now = 1_800_000_000;
        assert!(!c.is_trusted(&[1; 32], now));
        c.trust(&[1; 32], "laptop", Some("123456789"), now);
        c.trust(&[1; 32], "laptop again", None, now + 10);
        assert_eq!(c.trusted.len(), 1, "the same device once");
        assert!(c.is_trusted(&[1; 32], now + 89 * 86_400));
        assert!(!c.is_trusted(&[1; 32], now + 91 * 86_400), "90 days");
        assert!(!c.is_trusted(&[2; 32], now));
        c.trust(&[2; 32], "phone", None, now + 91 * 86_400);
        assert_eq!(c.trusted.len(), 1, "the expired one is dropped");
    }

    #[test]
    fn remembered_password_is_a_verifier() {
        let mut c = cfg();
        let salt = orbitdesk_proto::crypto::random_bytes::<16>().to_vec();
        let pw = orbitdesk_proto::crypto::random_password(12);
        let v = orbitdesk_proto::crypto::password_verifier(&salt, &pw);
        c.peers.insert("123456789".into(), Peer { saved_pw: Some(SavedPassword { salt: salt.clone(), verifier: v.to_vec() }), ..Default::default() });
        c.default_password = "fallback".into();
        let json = serde_json::to_string(&c).unwrap();
        assert!(!json.contains(&pw), "the password itself is never stored");
        let back: Config = serde_json::from_str(&json).unwrap();
        assert_eq!(back.peers["123456789"].saved_pw, c.peers["123456789"].saved_pw);
        assert_eq!(back.default_password, "fallback");
        let plain = serde_json::to_string(&Peer::default()).unwrap();
        assert!(!plain.contains("saved_pw"), "nothing written for peers without one");
    }
}

#[cfg(test)]
mod provision_tests {
    use super::*;
    use orbitdesk_proto::config::SignedProvision;

    fn cfg() -> Config {
        serde_json::from_value(serde_json::json!({
            "server": "ws://x", "uuid": "u", "secret": "s",
            "keypair": crypto::KeyPair::generate(), "salt": [1, 2]
        }))
        .unwrap()
    }

    fn signed(c: &ProvisionConfig, seed: u8) -> Found {
        let key = ed25519_dalek::SigningKey::from_bytes(&[seed; 32]);
        let (cfg, key) = SignedProvision::open(&SignedProvision::sign(c, &key)).unwrap();
        Found { cfg, key: Some(key), trusted: true, from: "test".into() }
    }

    #[test]
    fn pins_the_first_key() {
        let mut c = cfg();
        let p = ProvisionConfig { server: Some("wss://a.example.com".into()), app_name: Some("Acme".into()), lock_settings: true, permanent_password: Some("Secret-123".into()), ..Default::default() };
        apply_provision(&mut c, signed(&p, 1)).unwrap();
        assert_eq!(c.server, "wss://a.example.com");
        assert!(c.locked() && c.permanent.is_some() && c.provision_key.is_some());
        // Another server's file is refused, whatever it says.
        let evil = ProvisionConfig { server: Some("wss://evil.example.com".into()), ..Default::default() };
        assert!(apply_provision(&mut c, signed(&evil, 2)).is_err());
        assert_eq!(c.server, "wss://a.example.com");
        // An unsigned one can't change anything once a key is pinned.
        apply_provision(&mut c, Found { cfg: evil.clone(), key: None, trusted: false, from: "x".into() }).unwrap();
        assert_eq!(c.server, "wss://a.example.com");
        // The same server's newer file is taken.
        let p2 = ProvisionConfig { app_name: Some("Acme 2".into()), ..p };
        apply_provision(&mut c, signed(&p2, 1)).unwrap();
        assert_eq!(c.provision.app_name.as_deref(), Some("Acme 2"));
        // A fresh app with only an unsigned file: just the server.
        let mut f = cfg();
        apply_provision(&mut f, Found { cfg: ProvisionConfig { server: Some("wss://b".into()), lock_settings: true, ..Default::default() }, key: None, trusted: false, from: "x".into() }).unwrap();
        assert_eq!(f.server, "wss://b");
        assert!(!f.locked() && f.provision_key.is_none());
    }
}

/// The frame rate a session may ask for when no strategy sets one.
pub const DEFAULT_MAX_FPS: u16 = 240;

/// Two programs with one settings file: the app (or a host) that runs, and a
/// command (`orbitdesk set-password`) beside it.
#[cfg(test)]
mod shared_file_tests {
    use super::*;

    /// The settings as two programs loaded them, from a file of the test's own.
    fn two(name: &str) -> (PathBuf, Config, Config) {
        let folder = std::env::temp_dir().join(format!("orbitdesk-shared-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        let file = folder.join("config.json");
        let running = Config::load_at(file.clone()).unwrap();
        let command = Config::load_at(file.clone()).unwrap();
        (file, running, command)
    }

    fn written(file: &std::path::Path) -> Config {
        serde_json::from_slice(&std::fs::read(file).unwrap()).unwrap()
    }

    #[test]
    fn what_a_command_writes_is_taken_over() {
        let (_, mut running, mut command) = two("taken");
        assert!(!running.reread());
        command.set_permanent(Some("known to one"));
        command.save().unwrap();
        assert!(running.reread());
        assert_eq!(running.permanent, command.permanent);
        // Nothing the connection is made with changed.
        assert!(!running.take_moved());
        command.set_permanent(None);
        command.direct_access = true;
        command.server = "ws://other:21800".into();
        command.save().unwrap();
        assert!(running.reread());
        assert!(running.permanent.is_none() && running.direct_access && running.server == "ws://other:21800");
        assert!(running.take_moved() && !running.take_moved());
        assert!(!running.reread());
    }

    #[test]
    fn neither_change_is_lost() {
        let (file, mut running, mut command) = two("neither");
        // Saved by the command first, then by a window that hasn't looked.
        command.set_permanent(Some("new"));
        command.save().unwrap();
        running.theme = ThemePref::Dark;
        running.save().unwrap();
        assert_eq!(written(&file).permanent, command.permanent);
        assert_eq!(written(&file).theme, ThemePref::Dark);
        assert_eq!(running.permanent, command.permanent);
        // And a command that loaded before a window's change, and saves after it.
        let mut stale = Config::load_at(file.clone()).unwrap();
        running.quality = Quality::Best;
        running.save().unwrap();
        stale.direct_access = true;
        stale.save().unwrap();
        assert!(written(&file).quality == Quality::Best && written(&file).direct_access);
        assert!(stale.quality == Quality::Best);
        // The same setting, by both: the one who saves last.
        command.server = "ws://first".into();
        command.save().unwrap();
        running.server = "ws://second".into();
        running.save().unwrap();
        assert_eq!(written(&file).server, "ws://second");
    }

    #[test]
    fn computers_and_tags_of_both_are_kept() {
        let (file, mut running, mut command) = two("lists");
        running.book_add("111111111", None, &["work".into()]);
        running.save().unwrap();
        command.reread();
        // Both add, and one takes out what the other leaves.
        command.book_add("222222222", Some("Nas"), &["home".into()]);
        command.save().unwrap();
        running.book_add("333333333", None, &[]);
        running.remember_peer("111111111", None);
        running.save().unwrap();
        let all = written(&file);
        assert_eq!(all.book.len(), 3, "{:?}", all.book);
        assert!(all.tags.contains(&"home".into()) && all.tags.contains(&"work".into()));
        assert_eq!(all.peers["222222222"].alias, "Nas");
        command.reread();
        command.book_remove("111111111");
        command.save().unwrap();
        running.book_add("444444444", None, &[]);
        running.save().unwrap();
        assert_eq!(written(&file).book, ["333333333", "222222222", "444444444"].map(String::from).to_vec().into_iter().collect::<Vec<_>>());
    }

    #[test]
    fn a_half_written_file_does_not_count() {
        let (file, mut running, mut command) = two("half");
        let whole = std::fs::read(&file).unwrap();
        std::fs::write(&file, &whole[..whole.len() / 2]).unwrap();
        assert!(!running.reread());
        assert_eq!(running.server, command.server);
        // Nor an empty one; the next save makes it whole.
        std::fs::write(&file, b"").unwrap();
        assert!(!running.reread());
        running.theme = ThemePref::Light;
        running.save().unwrap();
        assert_eq!(written(&file).theme, ThemePref::Light);
        // One that finishes is taken over.
        command.reread();
        command.set_permanent(Some("new"));
        command.save().unwrap();
        assert!(running.reread() && running.permanent.is_some());
    }

    #[test]
    fn saves_at_the_same_moment_lose_nothing() {
        use std::sync::atomic::{AtomicBool, Ordering};
        let (file, mut running, mut command) = two("same-moment");
        let over = std::sync::Arc::new(AtomicBool::new(false));
        // One that reads whenever it likes never finds a file half written.
        let reader = std::thread::spawn({
            let (file, over) = (file.clone(), over.clone());
            move || {
                let mut read = 0;
                while !over.load(Ordering::Relaxed) {
                    if let Ok(bytes) = std::fs::read(&file) {
                        serde_json::from_slice::<Config>(&bytes).expect("half written");
                        read += 1;
                    }
                    std::thread::sleep(Duration::from_millis(1));
                }
                read
            }
        });
        // Two that do nothing but save are not given turns: on a slow disk one
        // can miss every gap the other leaves for all of TO_WRITE. It is told
        // so and keeps its change. No program saves like that, so here it tries
        // again, within a limit on the whole.
        let until = std::time::Instant::now() + Duration::from_secs(60);
        let save = move |cfg: &mut Config| {
            while let Err(e) = cfg.save() {
                assert!(format!("{e:#}").contains("holding the settings") && std::time::Instant::now() < until, "{e:#}");
            }
        };
        let host = std::thread::spawn(move || {
            for i in 0..40 {
                running.peers.entry(format!("host-{i}")).or_default();
                save(&mut running);
                running.reread();
            }
            running
        });
        for i in 0..40 {
            command.book_add(&format!("command-{i}"), None, &[]);
            save(&mut command);
        }
        let mut running = host.join().unwrap();
        over.store(true, Ordering::Relaxed);
        assert!(reader.join().unwrap() > 0);
        let all = written(&file);
        for i in 0..40 {
            assert!(all.peers.contains_key(&format!("host-{i}")), "host-{i}");
            assert!(all.book.contains(&format!("command-{i}")), "command-{i}");
        }
        running.reread();
        assert!(running.book.len() == 40 && running.peers.len() == all.peers.len());
    }

    #[test]
    fn the_organizations_rules_stay_whatever_the_file_says() {
        let (file, mut sharing, mut window) = two("rules");
        sharing.shares();
        let rules = Strategy {
            permanent_password: Some("theirs".into()),
            options: Some([("disable-change-permanent-password".to_string(), "Y".to_string()), ("enable-keyboard".to_string(), "N".to_string())].into()),
            ..Default::default()
        };
        sharing.apply_strategy(rules);
        sharing.save().unwrap();
        // A window that doesn't share takes them from the file.
        assert!(window.reread());
        assert!(window.flag("disable-change-permanent-password") && window.permanent_managed);
        // Somebody takes them out of the file by hand.
        let managed = sharing.permanent.clone();
        let mut hand = written(&file);
        hand.managed = Strategy::default();
        hand.permanent_managed = false;
        hand.set_permanent(Some("mine"));
        hand.theme = ThemePref::Dark;
        std::fs::write(&file, serde_json::to_vec_pretty(&hand).unwrap()).unwrap();
        sharing.reread();
        assert!(sharing.flag("disable-change-permanent-password") && sharing.permanent_managed);
        assert_eq!(sharing.permanent, managed);
        // What is the person's to change counts all the same.
        assert_eq!(sharing.theme, ThemePref::Dark);
        sharing.save().unwrap();
        assert!(written(&file).permanent_managed && written(&file).permanent == managed);
    }

    #[test]
    fn a_file_that_cannot_be_read_is_neither_wiped_nor_the_end_of_a_running_one() {
        let (file, mut running, _) = two("unreadable");
        let uuid = running.uuid.clone();
        for broken in [&b"{ \"server\": "[..], &[0xff, 0xfe, 0x00][..]] {
            std::fs::write(&file, broken).unwrap();
            assert!(!running.reread());
            assert_eq!(running.uuid, uuid);
            // A program that starts now says so, and leaves the file as it is.
            let e = Config::load_at(file.clone()).err().expect("new settings over a broken file");
            assert!(format!("{e:#}").contains("can't read"), "{e:#}");
            assert_eq!(std::fs::read(&file).unwrap(), broken);
        }
        // The running one writes its own again.
        running.save().unwrap();
        assert_eq!(written(&file).uuid, uuid);
        // No read error but "there is none" makes new settings.
        std::fs::remove_file(&file).unwrap();
        std::fs::create_dir(&file).unwrap();
        assert!(Config::load_at(file.clone()).is_err() && file.is_dir());
        assert!(running.save().is_err() && file.is_dir());
    }

    #[test]
    fn a_running_program_never_becomes_another_computer() {
        let (file, mut sharing, mut window) = two("stranger");
        sharing.shares();
        sharing.set_permanent(Some("kept"));
        sharing.book_add("1", None, &[]);
        sharing.save().unwrap();
        assert!(window.reread());
        // Deleted beside them, and something that starts makes a new computer.
        std::fs::remove_file(&file).unwrap();
        let mut new = Config::load_at(file.clone()).unwrap();
        new.set_permanent(Some("other"));
        new.book_add("2", None, &[]);
        new.save().unwrap();
        assert_ne!(new.uuid, sharing.uuid);
        let ours = |c: &Config| (c.uuid.clone(), c.secret.clone(), c.keypair.public.clone(), c.salt.clone(), c.permanent.clone(), c.book.clone());
        let kept = ours(&sharing);
        // One that doesn't share leaves the file as it is...
        assert!(!window.reread());
        assert!(ours(&window) == kept && written(&file).uuid == new.uuid);
        // ...the one that shares puts its own back.
        assert!(!sharing.reread());
        assert!(ours(&sharing) == kept && ours(&written(&file)) == kept);
        // Also when its own save is what meets the stranger.
        std::fs::write(&file, serde_json::to_vec_pretty(&new).unwrap()).unwrap();
        sharing.save().unwrap();
        assert!(ours(&sharing) == kept && ours(&written(&file)) == kept);
        // Another salt alone is a stranger: the password would never fit.
        let mut salted = written(&file);
        salted.salt = vec![0; 16];
        std::fs::write(&file, serde_json::to_vec_pretty(&salted).unwrap()).unwrap();
        assert!(!sharing.reread());
        assert!(ours(&written(&file)) == kept);
    }

    #[test]
    fn where_there_is_no_lock_the_settings_still_work() {
        let (file, mut running, _) = two("no-lock");
        let lock = file.with_extension("lock");
        std::fs::remove_file(&lock).unwrap();
        std::fs::create_dir(&lock).unwrap();
        let mut command = Config::load_at(file.clone()).unwrap();
        command.set_permanent(Some("new"));
        command.save().unwrap();
        assert!(running.reread() && running.permanent == command.permanent);
    }

    /// A lock file somebody else made (`sudo` under a strict umask) is still
    /// enough to lock by, read only.
    #[cfg(unix)]
    #[test]
    fn a_lock_file_that_cannot_be_written_still_serves() {
        use std::os::unix::fs::PermissionsExt;
        let (file, ..) = two("read-only-lock");
        let lock = file.with_extension("lock");
        std::fs::set_permissions(&lock, std::fs::Permissions::from_mode(0o400)).unwrap();
        lock_file(&lock).unwrap().try_lock_shared().unwrap();
        Config::load_at(file).unwrap().save().unwrap();
    }

    /// Without root nobody gives a file away, but a group of one's own can be
    /// given: what is made goes to the folder's, on the open file.
    #[cfg(unix)]
    #[test]
    fn what_is_made_goes_to_the_folders_owner() {
        use std::os::unix::fs::MetadataExt;
        let folder = std::env::temp_dir().join(format!("orbitdesk-owner-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        std::fs::create_dir_all(&folder).unwrap();
        let gid = |p: &std::path::Path| std::fs::metadata(p).unwrap().gid();
        let own = gid(&folder);
        let groups = std::process::Command::new("id").arg("-G").output().unwrap();
        let another = String::from_utf8_lossy(&groups.stdout)
            .split_whitespace()
            .filter_map(|g| g.parse::<u32>().ok())
            .find(|g| *g != own && std::os::unix::fs::chown(&folder, None, Some(*g)).is_ok());
        // An account with one group has none to give.
        let Some(another) = another else { return };
        let file = folder.join("config.json");
        let mut cfg = Config::load_at(file.clone()).unwrap();
        assert_eq!((gid(&file), gid(&folder.join("config.lock"))), (another, another));
        cfg.save().unwrap();
        assert_eq!(gid(&file), another);

        // A link put at the name gets nothing: the owner goes to what is open.
        let (made, elsewhere) = (folder.join("made"), folder.with_extension("elsewhere"));
        let _ = std::fs::remove_file(&elsewhere);
        let open = std::fs::File::create(&made).unwrap();
        std::fs::File::create(&elsewhere).unwrap();
        std::os::unix::fs::chown(&elsewhere, None, Some(own)).unwrap();
        std::fs::remove_file(&made).unwrap();
        std::os::unix::fs::symlink(&elsewhere, &made).unwrap();
        keep_owner(&open, &folder);
        assert_eq!((open.metadata().unwrap().gid(), gid(&elsewhere)), (another, own));
        let _ = (std::fs::remove_dir_all(folder), std::fs::remove_file(elsewhere));
    }

    #[test]
    fn a_held_file_is_waited_for_and_not_for_good() {
        let (file, mut running, mut command) = two("held");
        command.set_permanent(Some("new"));
        command.save().unwrap();
        let held = lock(&file, TO_WRITE).unwrap();
        // One that starts waits, and then starts all the same.
        let started = std::time::Instant::now();
        assert!(Config::load_at(file.clone()).is_ok());
        assert!(started.elapsed() >= TO_WRITE, "{:?}", started.elapsed());
        // Looking gives up soon, and takes it over once the file is free.
        let started = std::time::Instant::now();
        assert!(!running.reread());
        assert!(started.elapsed() < TO_WRITE, "{:?}", started.elapsed());
        let started = std::time::Instant::now();
        assert!(running.save().is_err());
        assert!(started.elapsed() >= TO_WRITE, "{:?}", started.elapsed());
        drop(held);
        assert!(running.reread() && running.permanent.is_some());
    }
}
