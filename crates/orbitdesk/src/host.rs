//! Host side of a session: someone is connecting to this computer.

use crate::{audio, capture, config::Accept, core::CoreRef, input::Injector, privacy, recording};
use anyhow::{anyhow, bail, Result};
use std::{
    collections::HashMap,
    path::PathBuf,
    sync::{
        atomic::{AtomicBool, AtomicUsize, Ordering},
        Arc, OnceLock,
    },
    time::{Duration, Instant},
};
use orbitdesk_proto::{
    crypto,
    msg::{DisplayInfo, HostInfo, Msg, Permissions, RemoteAction, SessionKind},
    rendezvous::{AuditEvent, Controller, RelayInfo, ToServer},
    transport,
};
use tokio::sync::{mpsc, Notify};
use tracing::{info, warn};

const MAX_FAILURES_PER_MINUTE: usize = 5;
/// How long an accept prompt waits for an answer.
const ASK_SECONDS: u64 = 60;
const MAX_TRIES: u32 = 3;
const NO_FILES: &str = "file transfer isn't allowed in this session";
/// How long a goodbye has to be read before the link is dropped.
const GOODBYE: Duration = Duration::from_secs(if cfg!(test) { 2 } else { 10 });
/// A session that owes a lock and from which nothing at all comes for this long
/// is over. A visitor with this feature pings every two seconds, and a network
/// that is gone tells nobody on a direct connection.
const SILENT: Duration = Duration::from_secs(if cfg!(test) { 6 } else { 120 });
/// A session ending this soon after its computer was told to restart is one
/// that will be back, unless it said goodbye.
const RESTARTS_WITHIN: Duration = Duration::from_secs(120);
/// How long a session that is over waits for the screen to be locked.
const LOCK_WAIT: Duration = Duration::from_secs(12);

/// Whether this session is to lock the computer when it ends.
fn owes_lock(core: &CoreRef, session: &str) -> bool {
    core.state.lock().unwrap().incoming.iter().any(|i| i.session == session && i.lock_at_end)
}

/// Does what was asked on a thread of its own, and says how it went. It goes on
/// though the session ends.
fn perform(a: RemoteAction, told: mpsc::UnboundedSender<(RemoteAction, Option<String>)>, who: String) {
    tokio::task::spawn_blocking(move || {
        let r = crate::actions::run(a);
        if let Err(e) = &r {
            warn!("{who}: {}: {e:#}", crate::actions::name(a));
        }
        let _ = told.send((a, r.err().map(|e| format!("{e:#}"))));
    });
}

/// The way to the other computer. A task of its own sends: they may stop
/// reading, and the session still does what the person here says.
struct Out {
    queue: mpsc::UnboundedSender<Msg>,
    /// Messages not sent whole yet.
    unsent: Arc<AtomicUsize>,
    /// Told after each one is.
    sent: Arc<Notify>,
    /// Why the task stopped sending.
    why: Arc<OnceLock<String>>,
    /// Only goodbyes still go.
    ending: Arc<AtomicBool>,
    task: Writer,
}

/// The task that sends. It goes when the session does, whoever has not read.
struct Writer(tokio::task::JoinHandle<Option<transport::SecureSink>>);

impl Drop for Writer {
    fn drop(&mut self) {
        self.0.abort();
    }
}

impl Out {
    fn start(mut tx: transport::SecureSink) -> Out {
        let (queue, mut waiting) = mpsc::unbounded_channel::<Msg>();
        let unsent = Arc::new(AtomicUsize::new(0));
        let sent = Arc::new(Notify::new());
        let why = Arc::new(OnceLock::new());
        let ending = Arc::new(AtomicBool::new(false));
        let task = tokio::spawn({
            let (unsent, sent, why, ending) = (unsent.clone(), sent.clone(), why.clone(), ending.clone());
            async move {
                while let Some(m) = waiting.recv().await {
                    if ending.load(Ordering::Acquire) && !matches!(m, Msg::Bye(_)) {
                        continue;
                    }
                    if let Err(e) = tx.send(&m).await {
                        let _ = why.set(format!("{e:#}"));
                        return None;
                    }
                    unsent.fetch_sub(1, Ordering::AcqRel);
                    sent.notify_one();
                }
                Some(tx)
            }
        });
        Out { queue, unsent, sent, why, ending, task: Writer(task) }
    }

    /// Puts `m` in line. Never waits.
    fn send(&self, m: Msg) -> Result<()> {
        self.unsent.fetch_add(1, Ordering::AcqRel);
        self.queue.send(m).map_err(|_| self.error())
    }

    fn unsent(&self) -> usize {
        self.unsent.load(Ordering::Acquire)
    }

    fn error(&self) -> anyhow::Error {
        anyhow!("{}", self.why.get().map_or("closed", String::as_str))
    }

    /// Drops what still waits, says `last` and gives the link back; or drops
    /// the link, when they haven't read that far in time.
    async fn goodbye(self, last: Msg) -> Option<transport::SecureSink> {
        self.ending.store(true, Ordering::Release);
        let _ = self.queue.send(last);
        let Out { queue, mut task, .. } = self;
        drop(queue);
        tokio::time::timeout(GOODBYE, &mut task.0).await.ok()?.ok().flatten()
    }
}

/// Where this computer's numbers for the copied files it sends start.
const HOST_COPIES: u32 = 0xC000_0000;

/// Stops the transfers `perms` no longer allows, and returns what to tell the
/// other side. Copied files are a clipboard and a file transfer both. What
/// comes in loses the file it was writing; what goes out is told to stop, and
/// leaves `downloads`, so that what it has still queued is dropped.
fn stop_transfers(
    perms: Permissions,
    downloads: &mut HashMap<u32, std::sync::Arc<crate::files::Progress>>,
    uploads: &mut crate::files::Receiver,
    copied_in: &mut HashMap<u32, PathBuf>,
) -> Vec<Msg> {
    let copying = perms.file_transfer && perms.clipboard;
    let over = |xfer| Msg::TransferDone { xfer, error: Some(NO_FILES.into()) };
    let mut said = Vec::new();
    downloads.retain(|&xfer, progress| {
        let allowed = if xfer >= HOST_COPIES { copying } else { perms.file_transfer };
        if !allowed {
            progress.cancel.store(true, Ordering::Relaxed);
            said.push(over(xfer));
        }
        allowed
    });
    for xfer in uploads.expected() {
        if if copied_in.contains_key(&xfer) { copying } else { perms.file_transfer } {
            continue;
        }
        uploads.cancel(xfer);
        copied_in.remove(&xfer);
        // The first stops an uploader that is still sending, the second ends
        // its transfer.
        said.push(Msg::FileError { xfer, msg: NO_FILES.into() });
        said.push(over(xfer));
    }
    said
}

/// A session kind whose main permission is off is refused up front.
fn kind_refused(kind: SessionKind, p: Permissions) -> Option<&'static str> {
    match kind {
        SessionKind::Control | SessionKind::View if !p.view => Some("seeing the screen isn't allowed on this computer"),
        SessionKind::FileTransfer if !p.file_transfer => Some("file transfer isn't allowed on this computer"),
        SessionKind::Tunnel if !p.tunnel => Some("TCP tunnels aren't allowed on this computer"),
        SessionKind::Terminal if !p.terminal => Some("the terminal isn't allowed on this computer"),
        SessionKind::Camera if !p.camera => Some("the camera isn't allowed on this computer"),
        _ => None,
    }
}

/// The displays there are to show now.
#[cfg(test)]
fn screens(core: &CoreRef) -> Vec<DisplayInfo> {
    let stand_in = core.state.lock().unwrap().screens.clone();
    stand_in.unwrap_or_else(capture::displays)
}

#[cfg(not(test))]
fn screens(_: &CoreRef) -> Vec<DisplayInfo> {
    capture::displays()
}

/// The cameras there are to show.
#[cfg(not(test))]
fn cameras() -> Vec<DisplayInfo> {
    crate::camera::list()
}

/// A test's stand-in: never the cameras of the computer the tests run on.
#[cfg(test)]
fn cameras() -> Vec<DisplayInfo> {
    vec![DisplayInfo { index: 0, name: "Camera".into(), width: 0, height: 0, primary: true }]
}

#[cfg(not(test))]
fn start_camera(_: &CoreRef, ctl: std::sync::Arc<capture::Control>, out: mpsc::Sender<Msg>) -> std::thread::JoinHandle<()> {
    crate::camera::spawn(ctl, out)
}

/// A test's stand-in for a camera: its first picture after `camera_after`, or
/// none at all.
#[cfg(test)]
fn start_camera(core: &CoreRef, ctl: std::sync::Arc<capture::Control>, out: mpsc::Sender<Msg>) -> std::thread::JoinHandle<()> {
    let after = core.state.lock().unwrap().camera_after;
    std::thread::spawn(move || {
        if let Some(wait) = after {
            std::thread::sleep(wait);
            let _ = out.blocking_send(Msg::Frame { seq: 1, display: 0, width: 1, height: 1, full: true, tiles: Vec::new() });
        }
        while !ctl.stop.load(Ordering::Acquire) {
            std::thread::sleep(Duration::from_millis(20));
        }
        drop(out);
    })
}

/// Starts recording what this computer plays, on a thread of its own.
fn start_capture(core: &CoreRef, out: mpsc::Sender<audio::Sound>) -> tokio::task::JoinHandle<Result<audio::Capture>> {
    #[cfg(test)]
    if core.state.lock().unwrap().sound_hangs {
        return audio::unanswered();
    }
    let voices = core.voices.clone();
    tokio::task::spawn_blocking(move || audio::Capture::start(out, voices))
}

/// A packet of what this computer played: a recording made here keeps it, and
/// it goes to the visitor who listens, unless a voice is among it.
fn take_sound(sound: audio::Sound, recording: Option<&mut recording::Recorder>, listens: bool) -> Option<Vec<u8>> {
    if let Some(r) = recording {
        r.audio(&sound.data);
    }
    (listens && !sound.voice).then_some(sound.data)
}

/// The sizes each display that can switch has.
fn all_modes() -> Vec<(u8, crate::resolution::Modes)> {
    (0..capture::displays().len()).filter_map(|i| crate::resolution::modes(i).map(|m| (i as u8, m))).filter(|(_, m)| m.list.len() > 1).collect()
}

/// A test's stand-in for a display that sleeps.
#[cfg(test)]
fn asleep(core: &CoreRef) -> bool {
    core.state.lock().unwrap().screen_asleep
}

#[cfg(not(test))]
fn asleep(_: &CoreRef) -> bool {
    false
}

fn locked_out(core: &CoreRef) -> bool {
    let mut st = core.state.lock().unwrap();
    st.failures.retain(|t| t.elapsed() < Duration::from_secs(60));
    st.failures.len() >= MAX_FAILURES_PER_MINUTE
}

#[allow(clippy::too_many_arguments)]
pub async fn run(
    core: CoreRef,
    to_server: mpsc::UnboundedSender<ToServer>,
    session: String,
    relay: RelayInfo,
    controller: Controller,
    kind: SessionKind,
    server_perms: Permissions,
    force: Permissions,
    controller_pubkey: Option<Vec<u8>>,
) {
    let who = controller.id.as_deref().map(orbitdesk_proto::id::pretty).unwrap_or_else(|| controller.ip.clone());
    if locked_out(&core) {
        let _ = to_server.send(ToServer::Rejected { session, reason: "too many wrong passwords, try again in a minute".into() });
        return;
    }
    let _ = to_server.send(ToServer::Accepted { session: session.clone() });
    let started = Instant::now();
    let joined = async {
        let keypair = core.cfg().keypair;
        let pinned = controller_pubkey.as_deref();
        // The controller comes over the relay, or over a direct path
        // through the routers when one opens: whichever it starts on.
        let relayed = async {
            let (sink, stream) = transport::ws_connect(&format!("{}?t={}", relay.url, relay.token)).await?;
            transport::handshake(sink, stream, &keypair, false, pinned).await
        };
        let punched = async {
            let (sink, stream) = crate::punch::host(&core, &to_server, &session, &controller.ip).await.ok_or_else(|| anyhow!("no direct path"))?;
            transport::handshake(sink, stream, &keypair, false, pinned).await
        };
        let (e, direct) = first_ok(relayed, punched).await?;
        serve(&core, &to_server, &session, &controller, Some(kind), (server_perms, force), e, direct).await
    };
    match joined.await {
        Ok(true) => {
            let _ = to_server.send(ToServer::Audit(AuditEvent::SessionEnd { session: session.clone(), seconds: started.elapsed().as_secs() }));
            // A one-time password is only good for one session.
            core.new_otp();
            info!("session from {who} ended");
        }
        Ok(false) => {}
        Err(e) => warn!("incoming session from {who}: {e:#}"),
    }
    {
        let mut state = core.state.lock().unwrap();
        state.incoming.retain(|i| i.session != session);
        // Nor is anyone left to answer, however the session ended.
        state.asks.retain(|a| a.session != session);
    }
    core.changed();
}

/// The first of two ways in that works: `(relayed, false)` or `(punched,
/// true)`. The relay's error wins when neither does.
async fn first_ok<T>(relayed: impl std::future::Future<Output = Result<T>>, punched: impl std::future::Future<Output = Result<T>>) -> Result<(T, bool)> {
    tokio::pin!(relayed);
    tokio::pin!(punched);
    let (mut relay_done, mut punch_done) = (false, false);
    let mut relay_err = None;
    loop {
        tokio::select! {
            r = &mut relayed, if !relay_done => match r {
                Ok(e) => return Ok((e, false)),
                Err(e) => { relay_done = true; relay_err = Some(e); }
            },
            r = &mut punched, if !punch_done => match r {
                Ok(e) => return Ok((e, true)),
                Err(_) => punch_done = true,
            },
        }
        if relay_done && punch_done {
            return Err(relay_err.unwrap_or_else(|| anyhow!("no way in")));
        }
    }
}

/// Returns Ok(true) when the session was authenticated.
#[allow(clippy::too_many_arguments)]
async fn serve(
    core: &CoreRef,
    to_server: &mpsc::UnboundedSender<ToServer>,
    session: &str,
    controller: &Controller,
    expected: Option<SessionKind>,
    (server_perms, force): (Permissions, Permissions),
    mut e: transport::Established,
    direct: bool,
) -> Result<bool> {
    // A password changed by the command line counts for this very visitor.
    core.reread_cfg();
    let cfg = core.cfg();
    // Small messages only until the controller is let in.
    e.rx.set_max_message(orbitdesk_proto::secure::PRE_AUTH_MAX_MESSAGE);
    let Some(Msg::Hello { kind, name, from_id, version, .. }) = recv_timeout(&mut e.rx, 15).await? else {
        bail!("expected hello");
    };
    let takes_changes = version.ends_with(orbitdesk_proto::msg::TAKES_CHANGES);
    if expected.is_some_and(|k| k != kind) {
        bail!("session kind mismatch");
    }
    let who = format!("{name}{}", from_id.as_deref().map(|i| format!(" ({})", orbitdesk_proto::id::pretty(i))).unwrap_or_default());
    let refuse = |reason: &str| Msg::AuthResult { ok: false, reason: Some(reason.into()), perms: Permissions::NONE, displays: vec![], info: None };
    // What the session may do: this computer's own permission settings plus
    // what the control role turns on, then capped by the control role, the
    // managed settings and the kind of session.
    let perms = cfg.local_perms().union(force).intersect(server_perms).intersect(cfg.host_perms()).for_kind(kind);
    let refused = if !cfg.incoming_allowed() {
        Some("this computer doesn't accept incoming sessions (managed by its organization)")
    } else if !cfg.ip_allowed(&controller.ip) {
        Some("your IP address isn't on this computer's whitelist")
    } else if cfg.require_login() && controller.user.is_none() {
        Some("this computer only lets in people logged in to its server")
    } else if cfg.only_window_open && !core.ui.load(Ordering::Relaxed) {
        Some("this computer only lets people in while its Orbitdesk window is open")
    } else {
        kind_refused(kind, perms)
    };
    if let Some(r) = refused {
        info!("refused {who}: {r}");
        if cfg.incoming_allowed() && !cfg.ip_allowed(&controller.ip) {
            // RustDesk's "access outside the IP whitelist" alarm.
            let _ = to_server.send(ToServer::Audit(AuditEvent::Alarm {
                kind: "ip_whitelist".into(),
                detail: format!("from {} ({})", from_id.as_deref().unwrap_or("?"), controller.ip),
            }));
        }
        e.tx.send(&refuse(r)).await?;
        return Ok(false);
    }
    let accept = cfg.accept_mode();
    let can_ask = core.ui.load(Ordering::Relaxed);
    // The strategy can ask for a click here even after the right password.
    let notify = cfg.always_notify();
    let pw_allowed = accept != Accept::Click;
    // Asking alone (no password) is only for the modes that allow a click.
    let ask_allowed = accept != Accept::Password && can_ask;
    // After "Switch sides" here, the other computer connects back with a
    // one-time token instead of a password.
    let switching = {
        let mut st = core.state.lock().unwrap();
        st.switch_tokens.retain(|t| t.at.elapsed() < Duration::from_secs(crate::core::SWITCH_SECONDS));
        st.switch_tokens.iter().any(|t| t.from.is_none() || t.from == from_id)
    };
    e.tx.send(&Msg::Challenge { salt: cfg.salt.clone(), password: pw_allowed || switching, approval: ask_allowed }).await?;
    let hash = e.handshake_hash;
    let switch_check = |p: &[u8]| {
        let mut st = core.state.lock().unwrap();
        let found = st.switch_tokens.iter().position(|t| {
            (t.from.is_none() || t.from == from_id)
                && crypto::ct_eq(p, &crypto::password_proof(&crypto::password_verifier(&cfg.salt, &t.token), &hash))
        });
        // Good for one session only.
        found.map(|i| st.switch_tokens.remove(i)).is_some()
    };
    let check = |p: &[u8]| {
        let otp = core.state.lock().unwrap().otp.clone();
        // "Password verification method": the one-time password, the
        // permanent one, or both. A permanent password set by the
        // organization always counts.
        let otp_ok = !otp.is_empty()
            && cfg.verify.one_time()
            && crypto::ct_eq(p, &crypto::password_proof(&crypto::password_verifier(&cfg.salt, &otp), &hash));
        let perm_ok = (cfg.verify.permanent() || cfg.permanent_managed) && cfg.permanent.as_deref().is_some_and(|v| {
            <[u8; 32]>::try_from(v).is_ok_and(|v| crypto::ct_eq(p, &crypto::password_proof(&v, &hash)))
        });
        if otp_ok {
            Some("one_time_password")
        } else if perm_ok {
            Some("permanent_password")
        } else {
            None
        }
    };
    // The person here may be asked to click Accept while the other side can
    // also type a password; whichever comes first lets them in.
    let mut asking: Option<tokio::sync::oneshot::Receiver<bool>> = None;
    let mut tries = 0;
    // How the session got in, for the audit log's Authentication column.
    let mut how: Vec<&'static str> = Vec::new();
    let ask_deadline = tokio::time::sleep(Duration::from_secs(ASK_SECONDS));
    tokio::pin!(ask_deadline);
    let end_ask = |core: &CoreRef| {
        core.state.lock().unwrap().asks.retain(|a| a.session != session);
        core.changed();
    };
    let start_ask = |core: &CoreRef| {
        info!("{who} asks to connect ({kind:?})");
        let (atx, arx) = tokio::sync::oneshot::channel();
        core.state.lock().unwrap().asks.push(crate::core::Ask {
            session: session.to_string(),
            who: who.clone(),
            user: controller.user.clone(),
            kind,
            perms,
            answer: std::sync::Arc::new(std::sync::Mutex::new(Some(atx))),
        });
        core.changed();
        arx
    };
    let admitted = loop {
        tokio::select! {
            a = async { asking.as_mut().unwrap().await }, if asking.is_some() => {
                asking = None;
                end_ask(core);
                if a.unwrap_or(false) {
                    info!("{who} was accepted");
                    how.push("accepted");
                    break true;
                }
                info!("{who} was not let in");
                let _ = e.tx.send(&refuse("the other person didn't accept")).await;
                break false;
            }
            _ = &mut ask_deadline, if asking.is_some() => {
                asking = None;
                end_ask(core);
                let _ = e.tx.send(&refuse("the other person didn't answer")).await;
                break false;
            }
            _ = tokio::time::sleep(Duration::from_secs(150)) => {
                let _ = e.tx.send(&refuse("took too long")).await;
                break false;
            }
            m = e.rx.recv() => {
                let Ok(Some(Msg::Auth { proof, ask_approval })) = m else { break false };
                if switching && proof.as_deref().is_some_and(|p| switch_check(p)) {
                    info!("{who} connected back after switching sides");
                    how.push("switch_sides");
                    break true;
                }
                if let Some(p) = proof.filter(|_| pw_allowed) {
                    if let Some(method) = check(&p) {
                        how.push(method);
                        // The two-step check, unless this device is trusted.
                        if cfg.two_factor.is_some() {
                            if cfg.is_trusted(&e.remote_key, recording::now_unix()) {
                                how.push("trusted_device");
                            } else if two_factor(core, &mut e.tx, &mut e.rx, &e.remote_key, &name, from_id.as_deref(), &who, &to_server, &controller.ip).await? {
                                how.push("two_step");
                            } else {
                                break false;
                            }
                        }
                        if !notify {
                            break true;
                        }
                        // Right password, and someone here must still click Accept.
                        if asking.is_none() {
                            if !can_ask {
                                e.tx.send(&refuse("nobody is at that computer to accept")).await?;
                                break false;
                            }
                            asking = Some(start_ask(core));
                            ask_deadline.as_mut().reset(tokio::time::Instant::now() + Duration::from_secs(ASK_SECONDS));
                        }
                        continue;
                    }
                    tries += 1;
                    core.state.lock().unwrap().failures.push(Instant::now());
                    let _ = to_server.send(ToServer::Audit(AuditEvent::Alarm {
                        kind: "wrong_password".into(),
                        detail: format!("from {} ({})", from_id.as_deref().unwrap_or("?"), controller.ip),
                    }));
                    if tries >= MAX_TRIES || locked_out(core) {
                        e.tx.send(&refuse("too many wrong passwords")).await?;
                        break false;
                    }
                    e.tx.send(&refuse("wrong password")).await?;
                } else if ask_approval && ask_allowed && asking.is_none() {
                    asking = Some(start_ask(core));
                    ask_deadline.as_mut().reset(tokio::time::Instant::now() + Duration::from_secs(ASK_SECONDS));
                } else if asking.is_some() {
                    // Already asked; wait for the answer.
                } else if !pw_allowed || !ask_approval {
                    e.tx.send(&refuse(if pw_allowed { "a password is needed" } else { "nobody is at that computer to accept" })).await?;
                    break false;
                }
            }
        }
    };
    if asking.is_some() {
        end_ask(core);
    }
    if !admitted {
        let_them_hang_up(&mut e.rx).await;
        return Ok(false);
    }
    e.rx.set_max_message(orbitdesk_proto::secure::MAX_MESSAGE);
    // Linux headless: no desktop to share, so the person connecting signs in
    // to an account here and its desktop starts on a virtual display.
    // The system service follows the display in front: the login screen
    // before anyone signs in, then their desktop.
    // A virtual desktop started for a session stops once no session shares it.
    #[cfg(target_os = "linux")]
    let mut _desktop: Option<crate::headless::InUse> = None;
    #[cfg(target_os = "linux")]
    if matches!(kind, SessionKind::Control | SessionKind::View) {
        tokio::task::spawn_blocking(crate::headless::follow_x).await?;
        _desktop = crate::headless::share_current();
    }
    #[cfg(target_os = "linux")]
    if _desktop.is_none() && matches!(kind, SessionKind::Control | SessionKind::View) && crate::headless::allowed(&cfg) && crate::headless::no_desktop() {
        let mut error = None;
        let mut started = false;
        for _ in 0..MAX_TRIES {
            e.tx.send(&Msg::LinuxLoginNeeded { error: error.take() }).await?;
            let Some(Msg::LinuxLogin { user, password }) = recv_timeout(&mut e.rx, 120).await? else {
                e.tx.send(&refuse("no Linux account was given")).await?;
                return Ok(false);
            };
            let who_signs = user.clone();
            match tokio::task::spawn_blocking(move || crate::headless::login(&user, &password)).await? {
                Ok(desk) => {
                    info!("{who} signed in to {who_signs} on {}", desk.display);
                    // The whole host shares this display while it runs.
                    std::env::set_var("XAUTHORITY", &desk.auth);
                    std::env::set_var("DISPLAY", &desk.display);
                    _desktop = Some(desk.in_use);
                    how.push("linux_login");
                    started = true;
                    break;
                }
                Err(err) => {
                    info!("{who}: Linux sign-in to {who_signs} failed: {err}");
                    core.state.lock().unwrap().failures.push(Instant::now());
                    error = Some(err.to_string());
                }
            }
        }
        if !started {
            e.tx.send(&refuse("couldn't sign in to that Linux account")).await?;
            return Ok(false);
        }
    }

    let displays = if kind == SessionKind::Camera { tokio::task::spawn_blocking(cameras).await? } else if wayland_screen() { Vec::new() } else { screens(&core) };
    if kind == SessionKind::Camera && displays.is_empty() {
        info!("refused {who}: no camera");
        e.tx.send(&refuse("this computer has no camera")).await?;
        return Ok(false);
    }
    // On Wayland the desktop portal shares the screen (and the mouse and
    // keyboard), after asking the person here once.
    #[cfg(target_os = "linux")]
    let mut portal: Option<std::sync::Arc<crate::wayland::Portal>> = None;
    #[cfg(target_os = "linux")]
    let displays = if (perms.view || perms.input) && crate::wayland::active() {
        let (want_input, token) = (perms.input, cfg.wayland_token.clone());
        match tokio::task::spawn_blocking(move || crate::wayland::Portal::start(want_input, token)).await? {
            Ok((p, token)) => {
                if token.is_some() && token != cfg.wayland_token {
                    core.update_cfg(|c| c.wayland_token = token);
                }
                let d = p.displays();
                portal = Some(p);
                d
            }
            Err(err) => {
                let reason = format!("{err:#}");
                info!("refused {who}: {reason}");
                e.tx.send(&refuse(&reason)).await?;
                return Ok(false);
            }
        }
    } else {
        displays
    };
    // What the other side's menu lists, to tell them when it changes. The
    // Wayland portal shares what was picked when it was asked.
    let mut listed = displays.clone();
    let relists = takes_changes && perms.view && matches!(kind, SessionKind::Control | SessionKind::View) && !wayland_screen();
    let cfg_id = core.state.lock().unwrap().id.clone().unwrap_or_default();
    e.tx.send(&Msg::AuthResult {
        ok: true,
        reason: None,
        perms,
        displays,
        info: Some(HostInfo {
            id: cfg_id,
            hostname: core.cfg().device_name(),
            os: std::env::consts::OS.into(),
            username: core.cfg().device_username(),
            version: format!("{}{}", env!("CARGO_PKG_VERSION"), orbitdesk_proto::msg::LOCKS_AT_END),
        }),
    })
    .await?;
    info!("{who} connected ({kind:?})");
    let cancel = std::sync::Arc::new(tokio::sync::Notify::new());
    let (peer_tx, mut peer_rx) = mpsc::unbounded_channel::<Msg>();
    let live = std::sync::Arc::new(std::sync::Mutex::new(perms));
    {
        let mut st = core.state.lock().unwrap();
        st.admit(crate::core::Incoming {
            session: session.to_string(),
            who: who.clone(),
            user: controller.user.clone(),
            kind,
            cancel: cancel.clone(),
            to_peer: peer_tx,
            chat: Vec::new(),
            perms: live.clone(),
            allowed: perms,
            started: std::time::Instant::now(),
            privacy: false,
            blocked: false,
            recording: false,
            host_recording: false,
            call: Default::default(),
            visitor: e.remote_key.clone(),
            serving: false,
            lock_at_end: false,
        });
    }
    core.changed();
    let _ = to_server.send(ToServer::Audit(AuditEvent::SessionStart {
        session: session.to_string(),
        peer_id: from_id.clone(),
        peer_name: name.clone(),
        peer_user: controller.user.clone(),
        kind,
        direct,
        auth: how.join(","),
    }));

    // Media + input.
    let ctl = capture::Control::new();
    let (max_q, max_fps) = cfg.quality_cap();
    ctl.quality.fetch_min(max_q as u32, Ordering::Relaxed);
    ctl.fps.fetch_min(max_fps as u32, Ordering::Relaxed);
    let mut told_input = false;
    let (frame_tx, mut frame_rx) = mpsc::channel::<Msg>(2);
    #[cfg(target_os = "linux")]
    let wayland_capture = portal.clone().filter(|_| perms.view);
    #[cfg(not(target_os = "linux"))]
    let wayland_capture: Option<()> = None;
    let capture_thread = if asleep(&core) {
        None
    } else if let Some(p) = wayland_capture {
        ctl.display.store(0, Ordering::Relaxed);
        #[cfg(target_os = "linux")]
        let t = crate::wayland::spawn_capture(p, ctl.clone(), frame_tx);
        #[cfg(not(target_os = "linux"))]
        let t = {
            let () = p;
            capture::spawn(ctl.clone(), frame_tx)
        };
        Some(t)
    } else if perms.view {
        Some(capture::spawn(ctl.clone(), frame_tx))
    } else if perms.camera {
        ctl.display.store(0, Ordering::Relaxed);
        Some(start_camera(&core, ctl.clone(), frame_tx))
    } else {
        None
    };
    // By when a camera session's first picture has to be here.
    let mut picture_due = (kind == SessionKind::Camera).then(|| tokio::time::Instant::now() + crate::camera::FIRST_PICTURE);
    #[cfg(target_os = "linux")]
    let injector = perms.input.then(|| Injector::spawn(ctl.clone(), core.pressed.clone(), &core.injectors, portal.clone().filter(|p| p.input)));
    #[cfg(not(target_os = "linux"))]
    let injector = perms.input.then(|| Injector::spawn(ctl.clone(), core.pressed.clone(), &core.injectors));
    let mut clip = perms.clipboard.then(crate::clipboard::subscribe);
    // File manager replies and outgoing file data, produced on blocking threads.
    let (fs_tx, mut fs_rx) = mpsc::channel::<Msg>(16);
    let mut downloads: HashMap<u32, std::sync::Arc<crate::files::Progress>> = Default::default();
    let mut uploads = crate::files::Receiver::default();
    let mut upload_failed = std::collections::HashSet::<u32>::new();
    // Copied files from the controller being written, and where they go.
    let mut clip_in = HashMap::<u32, PathBuf>::new();
    let mut clip_image = crate::clipboard::ImageParts::default();
    // Our own transfer numbers for copied files sent the other way; the
    // controller numbers its own from 1.
    let mut clip_xfer = HOST_COPIES;
    let (mut tunnels, mut tunnel_rx) = crate::tunnel::Tunnels::new();
    // A Terminal session's shell, started when the controller says its size.
    // Each shell has a channel of its own, so that what one taken away still
    // says goes nowhere.
    let (_, mut term_rx) = mpsc::channel::<crate::term::Ev>(1);
    let mut shell: Option<crate::term::Shell> = None;
    // Show something about this session in the connection window.
    let flag = |f: &dyn Fn(&mut crate::core::Incoming)| {
        if let Some(i) = core.state.lock().unwrap().incoming.iter_mut().find(|i| i.session == session) {
            f(i);
        }
        core.changed();
    };
    let audit = |ev: AuditEvent| {
        let _ = to_server.send(ToServer::Audit(ev));
    };
    // The controller records the session: its file name and since when.
    let mut ctl_rec: Option<(String, Instant)> = None;
    // This computer records the session itself when its strategy says so.
    let mut rec = None;
    if cfg.record_incoming() && perms.view {
        // Named after the other computer's ID (or name), shown as `who` inside.
        let label = from_id.clone().unwrap_or_else(|| name.clone());
        match recording::Recorder::create_named(&recording::dir(), &label, &who, true) {
            Ok(r) => {
                info!("recording the session with {who} to {}", r.path().display());
                audit(AuditEvent::Recording { session: session.to_string(), file: r.file_name(), seconds: 0, start: true });
                flag(&|i| i.host_recording = true);
                rec = Some(r);
            }
            Err(err) => warn!("can't record the session with {who}: {err:#}"),
        }
    }
    let out = Out::start(e.tx);
    if rec.is_some() {
        out.send(Msg::HostRecording(true))?;
    }
    // Sound: captured while the controller listens or this computer records.
    let (audio_tx, mut audio_rx) = mpsc::channel::<audio::Sound>(32);
    let mut audio_cap: Option<audio::Capture> = None;
    let mut audio_failed = false;
    // Started on a thread of its own: a sound system that doesn't answer holds
    // up nothing else.
    let mut audio_starting: Option<tokio::task::JoinHandle<Result<audio::Capture>>> = None;
    let mut want_audio = false;
    let mut audio_seq = 0u32;
    let mut privacy_on: Option<privacy::Guard> = None;
    let mut blocked: Option<crate::blockinput::Guard> = None;
    // A voice call: this microphone out, the controller's voice played here.
    let (voice_tx, mut voice_rx) = mpsc::channel::<Vec<u8>>(32);
    let mut voice: Option<audio::Voice> = None;
    // Results of actions run on a blocking thread.
    let (act_tx, mut act_rx) = mpsc::unbounded_channel::<(RemoteAction, Option<String>)>();
    // Locks asked for whose result hasn't come yet.
    let mut locks_asked = 0usize;
    let mut said_bye = false;
    let mut last_heard = tokio::time::Instant::now();
    macro_rules! update_audio {
        () => {{
            let need = live.lock().unwrap().audio && (want_audio || rec.is_some());
            if need && audio_cap.is_none() && audio_starting.is_none() && !audio_failed {
                audio_starting = Some(start_capture(&core, audio_tx.clone()));
            } else if !need && audio_cap.is_some() {
                audio_cap = None;
            }
        }};
    }

    macro_rules! stop_files {
        () => {{
            let perms = *live.lock().unwrap();
            for m in stop_transfers(perms, &mut downloads, &mut uploads, &mut clip_in) {
                out.send(m)?;
            }
        }};
    }

    // Stops what the person here has taken back. Done as they do it: a
    // terminal or a tunnel has nothing coming from the other side to notice it
    // by.
    macro_rules! take_back {
        () => {{
            let perms = *live.lock().unwrap();
            if !perms.privacy && privacy_on.take().is_some() {
                // The person here turned privacy mode off.
                flag(&|i| i.privacy = false);
                out.send(Msg::PrivacyState { on: false, error: Some("the person at that computer turned privacy mode off".into()) })?;
            }
            if (!perms.block_input || !perms.input) && blocked.take().is_some() {
                // The person here took the permission away.
                flag(&|i| i.blocked = false);
                out.send(Msg::ActionDone { action: RemoteAction::BlockInputOff, error: Some("the person at that computer unblocked their mouse and keyboard".into()) })?;
            }
            if !perms.terminal && shell.take().is_some() {
                // The person here turned the terminal off.
                term_rx = mpsc::channel(1).1;
                out.send(Msg::TermExit { code: None, error: Some("the person at that computer turned the terminal off".into()) })?;
            }
            if !perms.tunnel && !tunnels.is_empty() {
                // The person here turned tunnels off.
                for id in tunnels.close_all() {
                    out.send(Msg::TunnelClose { id })?;
                }
            }
            // Files under way, and copied files when the clipboard goes too.
            stop_files!();
            // A call is sound too: this microphone stops going out.
            let calling = core.state.lock().unwrap().incoming.iter().any(|i| i.session == session && i.call != crate::core::Call::None);
            if !perms.audio && calling {
                voice = None;
                flag(&|i| i.call = crate::core::Call::None);
                out.send(Msg::VoiceState { on: false, error: Some("voice calls aren't allowed in this session".into()) })?;
            }
            // Sound is captured while it may be sent, and again once it may.
            update_audio!();
        }};
    }

    // Which display the pointer or the window in front is on, when the
    // controller follows them.
    let (follow_tx, mut follow_rx) = mpsc::channel::<u8>(4);
    let follow = (kind == SessionKind::Control && perms.view).then(|| crate::follow::Follow::spawn(follow_tx));
    let mut rx = e.rx;
    // Displays whose size the person connected changed: their size before.
    let mut resized: std::collections::HashMap<u8, (String, (u32, u32))> = std::collections::HashMap::new();
    let result: Result<()> = async {
        update_audio!();
        if kind == SessionKind::Control && perms.input {
            for (i, m) in tokio::task::spawn_blocking(all_modes).await? {
                out.send(Msg::Resolutions { display: i, current: m.current, list: m.list })?;
            }
        }
        // "Auto disconnect after inactivity": nothing from the other side
        // (mouse, keys, files, chat) for this long closes the session.
        let idle = (cfg.idle_minutes > 0).then(|| Duration::from_secs(u64::from(cfg.idle_minutes) * 60));
        let mut last_active = tokio::time::Instant::now();
        let mut idle_check = tokio::time::interval(Duration::from_secs(15));
        // The remote printer (Windows hosts): jobs printed here go to the controller.
        let printing = cfg!(windows) && kind == SessionKind::Control && perms.printer;
        if printing {
            static INSTALLED: std::sync::Once = std::sync::Once::new();
            INSTALLED.call_once(|| {
                std::thread::spawn(|| {
                    if let Err(e) = crate::printer::install() {
                        warn!("remote printer: {e:#}");
                    }
                });
            });
        }
        let mut display_check = tokio::time::interval(Duration::from_secs(2));
        let mut print_check = tokio::time::interval(Duration::from_secs(1));
        let mut print_seen = None;
        // Held while what is printed here is for this session to have.
        let mut attending = (printing && live.lock().unwrap().printer).then(crate::printer::attend);
        flag(&|i| i.serving = true);
        loop {
            // One message on its way at a time: what is read or captured for
            // the next waits its turn. What they send is heard meanwhile, as
            // long as the answers to it don't pile up.
            let (free, room) = (out.unsent() == 0, out.unsent() < 64);
            // Sound doesn't: it is queued behind the little that waits, ahead
            // of the next piece of a file, or it would be dropped by the time
            // its turn came.
            let soon = out.unsent() < 8;
            tokio::select! {
                _ = cancel.notified() => break,
                _ = out.queue.closed() => return Err(out.error()),
                _ = tokio::time::sleep_until(last_heard + SILENT), if room && owes_lock(core, session) => {
                    info!("closing the session with {who}: nothing heard from it for {} s", SILENT.as_secs());
                    break;
                }
                _ = out.sent.notified(), if !free => {}
                started = async { audio_starting.as_mut().unwrap().await }, if audio_starting.is_some() => {
                    audio_starting = None;
                    match started? {
                        // Unless nobody wants it any more.
                        Ok(c) => if live.lock().unwrap().audio && (want_audio || rec.is_some()) {
                            audio_cap = Some(c);
                        },
                        Err(err) => {
                            audio_failed = true;
                            info!("no sound for {who}: {err:#}");
                            if want_audio {
                                out.send(Msg::AudioUnavailable(format!("{err:#}")))?;
                            }
                        }
                    }
                }
                _ = display_check.tick(), if relists && free => {
                    let now = tokio::task::spawn_blocking({
                        let core = core.clone();
                        move || screens(&core)
                    })
                    .await?;
                    // None at all is a screen that sleeps: what was there comes back.
                    if !now.is_empty() && now != listed {
                        info!("the displays changed: {} now", now.len());
                        // The one shown, or the last there is.
                        let last = now.len() as u32 - 1;
                        ctl.display.fetch_min(last, Ordering::Relaxed);
                        ctl.relist.store(true, Ordering::Release);
                        ctl.force_full.store(true, Ordering::Release);
                        out.send(Msg::Displays(now.clone()))?;
                        if kind == SessionKind::Control && perms.input {
                            for (i, m) in tokio::task::spawn_blocking(all_modes).await? {
                                out.send(Msg::Resolutions { display: i, current: m.current, list: m.list })?;
                            }
                        }
                        listed = now;
                    }
                }
                _ = print_check.tick(), if printing && free => {
                    let allowed = live.lock().unwrap().printer;
                    if allowed != attending.is_some() {
                        attending = allowed.then(crate::printer::attend);
                    }
                    if allowed {
                        let mut seen = print_seen.take();
                        let (job, seen) = tokio::task::spawn_blocking(move || (crate::printer::take_job(&mut seen), seen)).await?;
                        print_seen = seen;
                        match job {
                            Some(Ok(data)) => {
                                info!("sending a print job ({} KB) to {who}", data.len() >> 10);
                                audit(AuditEvent::Action { session: session.to_string(), action: "remote_print".into(), error: None });
                                out.send(Msg::PrintJob { name: "Print".into(), data })?;
                            }
                            Some(Err(e)) => warn!("remote printer: {e:#}"),
                            None => {}
                        }
                    }
                }
                // A camera that can't be opened, or opens and shows nothing,
                // would leave the visitor at a black window.
                _ = tokio::time::sleep_until(picture_due.unwrap_or_else(tokio::time::Instant::now)), if picture_due.is_some() => {
                    warn!("closing the camera session with {who}: no picture from the camera");
                    let _ = out.send(Msg::Bye(crate::camera::NO_PICTURE.into()));
                    break;
                }
                _ = idle_check.tick(), if idle.is_some() => {
                    if idle.is_some_and(|d| last_active.elapsed() >= d) {
                        info!("closing the session with {who}: no activity for {} minutes", cfg.idle_minutes);
                        let _ = out.send(Msg::Bye(format!("closed after {} minutes without activity", cfg.idle_minutes)));
                        break;
                    }
                }
                Some(mut m) = peer_rx.recv() => {
                    // The person here changed what the session may do.
                    if let Msg::Perms(p) = &m {
                        if !p.input {
                            // Keys and buttons held over there would stay down here.
                            if let Some(inj) = &injector { inj.release_all() }
                        }
                        if !p.recording {
                            if let Some((file, at)) = ctl_rec.take() {
                                info!("recording by {who} isn't allowed any more ({file})");
                                audit(AuditEvent::Recording { session: session.to_string(), file: format!("{file} (on the controller)"), seconds: at.elapsed().as_secs(), start: false });
                                flag(&|i| i.recording = false);
                            }
                        }
                    }
                    // The person here answered or ended a voice call.
                    if let Msg::VoiceState { on, .. } = m {
                        if on && voice.is_none() {
                            let (t, voices) = (voice_tx.clone(), core.voices.clone());
                            match tokio::task::spawn_blocking(move || audio::Voice::start(t, &voices)).await? {
                                Ok((v, why)) => {
                                    if let Some(w) = why {
                                        info!("voice call with {who} without this microphone: {w}");
                                    }
                                    voice = Some(v);
                                    // Why the computer goes silent for them.
                                    m = Msg::VoiceState { on: true, error: Some(orbitdesk_proto::msg::NO_SOUND_IN_CALL.into()) };
                                    flag(&|i| i.call = crate::core::Call::On);
                                    audit(AuditEvent::Action { session: session.to_string(), action: "voice_call".into(), error: None });
                                    info!("voice call with {who}");
                                }
                                Err(err) => {
                                    flag(&|i| i.call = crate::core::Call::None);
                                    m = Msg::VoiceState { on: false, error: Some(format!("the other computer can't play sound: {err:#}")) };
                                }
                            }
                        } else if !on {
                            voice = None;
                            flag(&|i| i.call = crate::core::Call::None);
                        }
                    }
                    let took_back = matches!(m, Msg::Perms(_));
                    out.send(m)?;
                    if took_back {
                        take_back!();
                    }
                }
                Some(p) = voice_rx.recv(), if soon => if voice.is_some() { out.send(Msg::Voice(p))? },
                Some(ev) = term_rx.recv(), if free => match ev {
                    crate::term::Ev::Data(d) => out.send(Msg::TermData(d))?,
                    crate::term::Ev::Exit(code) => {
                        info!("the terminal for {who} ended ({code:?})");
                        shell = None;
                        out.send(Msg::TermExit { code, error: None })?;
                    }
                },
                Some(m) = fs_rx.recv(), if free => {
                    stop_files!();
                    // What a stopped download had already read goes nowhere.
                    if let Msg::FileStart { xfer, .. } | Msg::FileChunk { xfer, .. } | Msg::FileEnd { xfer } | Msg::TransferDone { xfer, .. } = &m {
                        if !downloads.contains_key(xfer) {
                            continue;
                        }
                    }
                    if let Msg::TransferDone { xfer, error } = &m {
                        downloads.remove(xfer);
                        if let Some(e) = error { info!("download {xfer} by {who} failed: {e}") }
                    }
                    out.send(m)?
                }
                Some(c) = async { match clip.as_mut() { Some(c) => c.rx.recv().await, None => std::future::pending().await } }, if free => {
                    use crate::clipboard::Content;
                    let perms = *live.lock().unwrap();
                    if perms.clipboard {
                        match c {
                            Content::Text(t) => out.send(Msg::Clipboard(t))?,
                            // Said where it was copied: in this app's window,
                            // or where there is none, to the other side.
                            Content::TooBig if core.ui.load(Ordering::Relaxed) => {
                                core.state.lock().unwrap().copy_too_big = true;
                                core.changed();
                            }
                            Content::TooBig => {
                                if takes_changes {
                                    out.send(Msg::ClipboardTooBig)?;
                                }
                            }
                            Content::Image(png) => {
                                let n = png.len().div_ceil(crate::clipboard::IMAGE_CHUNK);
                                for (i, part) in png.chunks(crate::clipboard::IMAGE_CHUNK).enumerate() {
                                    out.send(Msg::ClipboardImage { png: part.to_vec(), more: i + 1 < n })?;
                                }
                            }
                            Content::Files(paths) if perms.file_transfer => {
                                let size = tokio::task::spawn_blocking({
                                    let paths = paths.clone();
                                    move || crate::clipboard::files_size(&paths, crate::clipboard::MAX_FILES)
                                }).await?;
                                if size > crate::clipboard::MAX_FILES {
                                    info!("copied files are too big to send to {who}");
                                } else {
                                    clip_xfer = clip_xfer.wrapping_add(1).max(0xC000_0001);
                                    let xfer = clip_xfer;
                                    for p in &paths {
                                        let _ = to_server.send(ToServer::Audit(AuditEvent::File { session: session.to_string(), path: p.display().to_string(), size, upload: false, clipboard: true }));
                                    }
                                    out.send(Msg::ClipboardFiles { xfer })?;
                                    let progress = std::sync::Arc::new(crate::files::Progress::default());
                                    downloads.insert(xfer, progress.clone());
                                    let fs_tx = fs_tx.clone();
                                    tokio::task::spawn_blocking(move || crate::files::send_many(xfer, &paths, &fs_tx, &progress));
                                }
                            }
                            Content::Files(_) => {}
                        }
                    }
                }
                Some(ev) = tunnel_rx.recv(), if free => {
                    use crate::tunnel::Ev;
                    match ev {
                        Ev::Connected { id, stream } => {
                            if live.lock().unwrap().tunnel {
                                tunnels.attach(id, stream);
                                out.send(Msg::TunnelOpened { id })?;
                            } else {
                                out.send(Msg::TunnelClose { id })?;
                            }
                        }
                        Ev::Failed { id, error } => {
                            info!("tunnel {id} for {who} failed: {error}");
                            out.send(Msg::TunnelClose { id })?;
                        }
                        Ev::Data { id, data } => out.send(Msg::TunnelData { id, data })?,
                        Ev::Closed { id } => if tunnels.close(id) { out.send(Msg::TunnelClose { id })? },
                        Ev::Incoming { .. } => {}
                    }
                }
                Some(p) = audio_rx.recv(), if soon => {
                    let listens = want_audio && live.lock().unwrap().audio;
                    if let Some(data) = take_sound(p, rec.as_mut(), listens) {
                        audio_seq = audio_seq.wrapping_add(1);
                        out.send(Msg::Audio { seq: audio_seq, data })?;
                    }
                }
                Some(d) = follow_rx.recv(), if free => out.send(Msg::FollowDisplay(d))?,
                Some((action, error)) = act_rx.recv() => {
                    locks_asked = locks_asked.saturating_sub(usize::from(action == RemoteAction::LockScreen));
                    if error.is_some() && matches!(action, RemoteAction::Restart | RemoteAction::Elevate) {
                        core.state.lock().unwrap().restarting = None;
                    }
                    audit(AuditEvent::Action { session: session.to_string(), action: crate::actions::name(action).into(), error: error.clone() });
                    out.send(Msg::ActionDone { action, error })?;
                }
                // Only while capturing: a closed channel is always ready and
                // would spin this loop (file transfer, tunnel and terminal sessions).
                f = frame_rx.recv(), if capture_thread.is_some() && free => match f {
                    Some(f) => {
                        picture_due = None;
                        if let (Some(r), Msg::Frame { width, height, full, tiles, .. }) = (rec.as_mut(), &f) {
                            r.frame(*width, *height, *full, tiles);
                            if r.wants_full() {
                                ctl.force_full.store(true, Ordering::Release);
                            }
                        }
                        out.send(f)?
                    }
                    None => if perms.view || perms.camera { bail!("capture stopped") },
                },
                m = rx.recv(), if room => {
                    let Some(m) = m? else { break };
                    last_heard = tokio::time::Instant::now();
                    let perms = *live.lock().unwrap();
                    if !matches!(m, Msg::FrameAck { .. } | Msg::Ping(_) | Msg::Pong(_)) {
                        last_active = tokio::time::Instant::now();
                    }
                    match m {
                        Msg::FrameAck { .. } => ctl.ack(),
                        Msg::SelectDisplay(i) => {
                            ctl.display.store(i as u32, Ordering::Relaxed);
                            ctl.force_full.store(true, Ordering::Release);
                            // Another camera, picked while none showed yet,
                            // gets its own time.
                            picture_due = picture_due.map(|_| tokio::time::Instant::now() + crate::camera::FIRST_PICTURE);
                        }
                        Msg::SetQuality { quality, fps } => {
                            ctl.quality.store(quality.min(max_q) as u32, Ordering::Relaxed);
                            ctl.fps.store(fps.min(max_fps) as u32, Ordering::Relaxed);
                        }
                        Msg::Refresh => ctl.force_full.store(true, Ordering::Release),
                        Msg::SetFollow { cursor, window } => if let Some(f) = &follow { f.set(cursor, window) },
                        Msg::SetResolution { display, width, height } if kind == SessionKind::Control && perms.input => {
                            let i = display as usize;
                            let r = tokio::task::spawn_blocking(move || {
                                // Written down before it is done, so that it
                                // comes back though this program is killed.
                                let name = crate::resolution::name(i)?;
                                let before = crate::leftovers::here().resize(&crate::leftovers::Here, &name, (width, height))?;
                                anyhow::Ok((name, before, crate::resolution::modes(i)))
                            })
                            .await?;
                            match r {
                                Ok((name, before, now)) => {
                                    info!("{who} set display {} to {width}x{height}", i + 1);
                                    if before != (width, height) {
                                        resized.entry(display).or_insert((name, before));
                                    }
                                    ctl.relist.store(true, Ordering::Release);
                                    ctl.force_full.store(true, Ordering::Release);
                                    if let Some(m) = now {
                                        out.send(Msg::Resolutions { display, current: m.current, list: m.list })?;
                                    }
                                }
                                Err(e) => {
                                    warn!("{who}: changing display {} to {width}x{height}: {e:#}", i + 1);
                                    if let Some(m) = tokio::task::spawn_blocking(move || crate::resolution::modes(i)).await? {
                                        out.send(Msg::Resolutions { display, current: m.current, list: m.list })?;
                                    }
                                }
                            }
                        }
                        // A recording here keeps JPEG tiles, which is what
                        // the recording file holds.
                        Msg::SetCodec(c) => ctl.set_codec(if rec.is_some() { orbitdesk_proto::msg::VideoCodec::Jpeg } else { c }),
                        m @ (Msg::MouseMove { .. } | Msg::MouseButton { .. } | Msg::Scroll { .. } | Msg::Key { .. } | Msg::Text(_)) => {
                            if perms.input {
                                if let Some(inj) = &injector { inj.send(m) }
                            } else if !told_input {
                                told_input = true;
                                info!("{who}: mouse and keyboard aren't allowed in this session; input ignored");
                            }
                        }
                        Msg::Action(a @ (RemoteAction::PrivacyOn | RemoteAction::PrivacyOff)) => {
                            let on = a == RemoteAction::PrivacyOn;
                            let error = if !on {
                                privacy_on = None;
                                None
                            } else if !perms.privacy {
                                Some("privacy mode isn't allowed on that computer".to_string())
                            } else if privacy_on.is_some() {
                                None
                            } else {
                                match tokio::task::spawn_blocking(privacy::enable).await? {
                                    Ok(g) => {
                                        privacy_on = Some(g);
                                        None
                                    }
                                    Err(err) => Some(format!("{err:#}")),
                                }
                            };
                            let now = privacy_on.is_some();
                            info!("{who}: privacy mode {}{}", if now { "on" } else { "off" }, error.as_deref().map(|e| format!(" ({e})")).unwrap_or_default());
                            audit(AuditEvent::Action { session: session.to_string(), action: crate::actions::name(a).into(), error: error.clone() });
                            flag(&|i| i.privacy = now);
                            ctl.force_full.store(true, Ordering::Release);
                            out.send(Msg::PrivacyState { on: now, error })?;
                        }
                        Msg::Action(a @ (RemoteAction::BlockInputOn | RemoteAction::BlockInputOff)) => {
                            let on = a == RemoteAction::BlockInputOn;
                            let error = if !on {
                                blocked = None;
                                None
                            } else if !perms.block_input || !perms.input || kind != SessionKind::Control {
                                Some("blocking the mouse and keyboard isn't allowed on that computer".to_string())
                            } else if blocked.is_some() {
                                None
                            } else {
                                match tokio::task::spawn_blocking(crate::blockinput::enable).await? {
                                    Ok(g) => {
                                        blocked = Some(g);
                                        None
                                    }
                                    Err(err) => Some(format!("{err:#}")),
                                }
                            };
                            let now = blocked.is_some();
                            info!("{who}: user input {}{}", if now { "blocked" } else { "unblocked" }, error.as_deref().map(|e| format!(" ({e})")).unwrap_or_default());
                            audit(AuditEvent::Action { session: session.to_string(), action: crate::actions::name(a).into(), error: error.clone() });
                            flag(&|i| i.blocked = now);
                            let state = if now { RemoteAction::BlockInputOn } else { RemoteAction::BlockInputOff };
                            out.send(Msg::ActionDone { action: state, error })?;
                        }
                        Msg::Action(a) => {
                            let allowed = match a {
                                RemoteAction::CtrlAltDel => perms.input,
                                RemoteAction::LockScreen => perms.input || perms.actions,
                                RemoteAction::Elevate => perms.input && kind == SessionKind::Control,
                                _ => perms.actions,
                            };
                            if !allowed {
                                out.send(Msg::ActionDone { action: a, error: Some("that isn't allowed in this session".into()) })?;
                            } else if a == RemoteAction::CtrlAltDel && !crate::actions::ctrl_alt_del_is_sas() {
                                // Typed as keys where there is no system service to do it for real.
                                if let Some(inj) = &injector { inj.send(Msg::Action(a)) }
                                let _ = act_tx.send((a, None));
                            } else {
                                info!("{who} asks: {}", crate::actions::name(a));
                                locks_asked += usize::from(a == RemoteAction::LockScreen);
                                if matches!(a, RemoteAction::Restart | RemoteAction::Elevate) {
                                    core.state.lock().unwrap().restarting = Some(Instant::now());
                                }
                                perform(a, act_tx.clone(), who.clone());
                            }
                        }
                        Msg::SwitchSides(token) => {
                            // The controller wants to be controlled: open a
                            // session to it from here, with its token.
                            let error = if !perms.input {
                                Some("switching sides needs control of this computer")
                            } else if !core.ui.load(Ordering::Relaxed) {
                                Some("nobody is at the other computer to see the switched session")
                            } else if from_id.is_none() {
                                Some("this session came straight over the network, without an ID to connect back to")
                            } else if token.len() < 16 || token.len() > 128 {
                                Some("that switch request isn't valid")
                            } else {
                                None
                            };
                            match error {
                                Some(e) => out.send(Msg::ActionDone { action: RemoteAction::SwitchSides, error: Some(e.into()) })?,
                                None => {
                                    info!("{who} asks to switch sides");
                                    audit(AuditEvent::Action { session: session.to_string(), action: "switch_sides".into(), error: None });
                                    core.state.lock().unwrap().switch_out.push((from_id.clone().unwrap_or_default(), token));
                                    core.changed();
                                }
                            }
                        }
                        Msg::VoiceCall(true) => {
                            let error = if !perms.audio || kind != SessionKind::Control {
                                Some("voice calls aren't allowed in this session")
                            } else if !core.ui.load(Ordering::Relaxed) {
                                Some("nobody is at that computer to answer")
                            } else {
                                None
                            };
                            match error {
                                Some(e) => out.send(Msg::VoiceState { on: false, error: Some(e.into()) })?,
                                None if voice.is_none() => {
                                    info!("{who} asks for a voice call");
                                    flag(&|i| i.call = crate::core::Call::Ringing);
                                }
                                None => {}
                            }
                        }
                        Msg::VoiceCall(false) => {
                            if voice.take().is_some() {
                                info!("{who} ended the voice call");
                            }
                            flag(&|i| i.call = crate::core::Call::None);
                        }
                        Msg::Voice(d) => if let Some(v) = &voice { v.push(d) },
                        Msg::AudioOn(on) => {
                            want_audio = on;
                            if on {
                                // Ask again after a failure: the sound server may be back.
                                audio_failed = false;
                            }
                            update_audio!();
                        }
                        Msg::Recording { on, file, seconds } => {
                            if on && perms.recording && ctl_rec.is_none() {
                                info!("{who} started recording this session ({file})");
                                audit(AuditEvent::Recording { session: session.to_string(), file: format!("{file} (on the controller)"), seconds, start: true });
                                flag(&|i| i.recording = true);
                                ctl_rec = Some((file, Instant::now()));
                            } else if !on && ctl_rec.take().is_some() {
                                info!("{who} stopped recording this session ({file})");
                                audit(AuditEvent::Recording { session: session.to_string(), file: format!("{file} (on the controller)"), seconds, start: false });
                                flag(&|i| i.recording = false);
                            }
                        }
                        Msg::Clipboard(t) => if perms.clipboard { crate::clipboard::set(t) },
                        Msg::ClipboardImage { png, more } => {
                            if let Some(png) = clip_image.push(png, more) {
                                if perms.clipboard { crate::clipboard::set_content(crate::clipboard::Content::Image(png)) }
                            }
                        }
                        Msg::ClipboardFiles { xfer } if perms.clipboard && perms.file_transfer => {
                            match crate::clipboard::new_files_dir() {
                                Ok(dir) => {
                                    info!("{who} copied files; writing them to {}", dir.display());
                                    // Only the newest copy counts.
                                    for old in clip_in.drain().map(|(x, _)| x).collect::<Vec<_>>() { uploads.cancel(old) }
                                    uploads.expect(xfer, dir.clone(), None);
                                    clip_in.insert(xfer, dir);
                                }
                                Err(e) => warn!("no folder for copied files: {e}"),
                            }
                        }
                        Msg::ClipboardFiles { .. } => {}
                        Msg::Chat(t) => if perms.chat() {
                            info!("chat from {who}: {t}");
                            let mut st = core.state.lock().unwrap();
                            if let Some(i) = st.incoming.iter_mut().find(|i| i.session == session) {
                                i.chat.push(crate::core::ChatLine { mine: false, text: t });
                            }
                            drop(st);
                            core.changed();
                        },
                        m @ (Msg::Roots { .. } | Msg::ListDir { .. } | Msg::Mkdir { .. } | Msg::Remove { .. } | Msg::Rename { .. })
                            if perms.file_transfer =>
                        {
                            if matches!(m, Msg::Remove { .. } | Msg::Rename { .. } | Msg::Mkdir { .. }) {
                                info!("{who}: {m:?}");
                            }
                            let fs_tx = fs_tx.clone();
                            tokio::task::spawn_blocking(move || {
                                if let Some(r) = crate::files::handle_request(&m) {
                                    let _ = fs_tx.blocking_send(r);
                                }
                            });
                        }
                        Msg::Download { xfer, path } if perms.file_transfer => {
                            info!("{who} downloads {path}");
                            let size = std::fs::metadata(&path).map(|m| m.len()).unwrap_or(0);
                            let _ = to_server.send(ToServer::Audit(AuditEvent::File { session: session.to_string(), path: path.clone(), size, upload: false, clipboard: false }));
                            let progress = std::sync::Arc::new(crate::files::Progress::default());
                            downloads.insert(xfer, progress.clone());
                            let fs_tx = fs_tx.clone();
                            tokio::task::spawn_blocking(move || crate::files::send_tree(xfer, std::path::Path::new(&path), &fs_tx, &progress));
                        }
                        Msg::FileCancel { xfer } => {
                            if let Some(p) = downloads.get(&xfer) { p.cancel.store(true, Ordering::Relaxed) }
                            uploads.cancel(xfer);
                        }
                        Msg::Upload { xfer, dir } if perms.file_transfer => {
                            info!("{who} uploads into {dir}");
                            uploads.expect(xfer, std::path::PathBuf::from(dir), None);
                        }
                        // File transfer is off for this session: say so rather than go quiet.
                        Msg::Roots { req } | Msg::ListDir { req, .. } | Msg::Mkdir { req, .. } | Msg::Remove { req, .. } | Msg::Rename { req, .. } => {
                            out.send(Msg::FsError { req, msg: NO_FILES.into() })?;
                        }
                        Msg::Download { xfer, .. } | Msg::Upload { xfer, .. } => {
                            out.send(Msg::TransferDone { xfer, error: Some(NO_FILES.into()) })?;
                        }
                        m @ (Msg::FileStart { .. } | Msg::FileChunk { .. } | Msg::FileEnd { .. } | Msg::TransferDone { .. }) => {
                            // Taken back while more of it was on the way.
                            stop_files!();
                            let start = match &m { Msg::FileStart { xfer, path, size, .. } => Some((path.clone(), *size, clip_in.contains_key(xfer))), _ => None };
                            if let Some((xfer, r)) = uploads.handle(m) {
                                if let Some((path, size, clipboard)) = start {
                                    let _ = to_server.send(ToServer::Audit(AuditEvent::File { session: session.to_string(), path, size, upload: true, clipboard }));
                                }
                                match r {
                                    crate::files::Received::Done { files, bytes, error } => {
                                        upload_failed.remove(&xfer);
                                        info!("received {files} files ({bytes} bytes) from {who}");
                                        if let Some(dir) = clip_in.remove(&xfer) {
                                            match error {
                                                Some(e) => info!("copied files from {who} failed: {e}"),
                                                None => crate::clipboard::set_content(crate::clipboard::Content::Files(crate::clipboard::files_in(&dir))),
                                            }
                                        } else {
                                            out.send(Msg::TransferDone { xfer, error })?;
                                        }
                                    }
                                    crate::files::Received::Progress => {
                                        if let Some(e) = uploads.error(xfer) {
                                            if upload_failed.insert(xfer) {
                                                out.send(Msg::FileError { xfer, msg: e.to_string() })?;
                                            }
                                        }
                                    }
                                }
                            }
                        }
                        Msg::TunnelOpen { id, host, port } if perms.tunnel => {
                            info!("{who} opens a tunnel to {host}:{port}");
                            let _ = to_server.send(ToServer::Audit(AuditEvent::Tunnel { session: session.to_string(), host: host.clone(), port }));
                            crate::tunnel::connect(id, host, port, tunnels.ev_tx.clone());
                        }
                        Msg::TunnelOpen { id, .. } => out.send(Msg::TunnelClose { id })?,
                        Msg::TunnelData { id, data } if perms.tunnel => {
                            // What it goes to may have stopped reading.
                            tokio::select! {
                                taken = tunnels.data(id, data) => if !taken {
                                    out.send(Msg::TunnelClose { id })?;
                                },
                                _ = cancel.notified() => break,
                                // The message that closes the tunnels is on its way.
                                _ = async {
                                    while live.lock().unwrap().tunnel {
                                        tokio::time::sleep(Duration::from_millis(50)).await;
                                    }
                                } => {}
                            }
                        }
                        Msg::TunnelClose { id } => {
                            tunnels.close(id);
                        }
                        Msg::TermSize { cols, rows } if kind == SessionKind::Terminal && perms.terminal => match &shell {
                            Some(sh) => sh.resize(cols, rows),
                            None => {
                                let (t, said) = mpsc::channel(64);
                                term_rx = said;
                                match tokio::task::spawn_blocking(move || crate::term::Shell::spawn(cols, rows, t)).await? {
                                    Ok(sh) => {
                                        info!("{who} opened a terminal");
                                        shell = Some(sh);
                                    }
                                    Err(err) => out.send(Msg::TermExit { code: None, error: Some(format!("{err:#}")) })?,
                                }
                            }
                        },
                        Msg::TermData(d) if perms.terminal => {
                            if let Some(sh) = shell.as_mut() {
                                if let Err(err) = sh.write(&d) {
                                    info!("terminal for {who}: {err:#}");
                                }
                            }
                        }
                        Msg::Ping(n) => out.send(Msg::Pong(n))?,
                        // "Lock the computer when the session ends": done here, however it ends.
                        Msg::LockAtEnd(on) if kind == SessionKind::Control => {
                            info!("{who}: lock at the end {}", if on { "on" } else { "off" });
                            flag(&|i| i.lock_at_end = on);
                        }
                        Msg::Bye(_) => {
                            said_bye = true;
                            break;
                        }
                        _ => {}
                    }
                }
            }
        }
        Ok(())
    }
    .await;
    // Lock first, so that the desktop isn't shown open while the rest is put
    // back: "Lock the computer when the session ends", and a lock asked for on
    // the way out, as 0.1.2 asks as it hangs up.
    let (due, restarting) = {
        let mut state = core.state.lock().unwrap();
        (state.lock_due(session), state.restarting.is_some_and(|at| at.elapsed() < RESTARTS_WITHIN))
    };
    if due && locks_asked == 0 {
        let p = *live.lock().unwrap();
        // Back in a moment: locking now would only be in their way.
        let reconnecting = restarting && !said_bye;
        if (p.input || p.actions) && !reconnecting {
            info!("locking the screen: the session with {who} ended");
            perform(RemoteAction::LockScreen, act_tx.clone(), who.clone());
            locks_asked += 1;
        }
    }
    while locks_asked > 0 {
        let Ok(Some((action, error))) = tokio::time::timeout(LOCK_WAIT, act_rx.recv()).await else { break };
        locks_asked = locks_asked.saturating_sub(usize::from(action == RemoteAction::LockScreen));
        audit(AuditEvent::Action { session: session.to_string(), action: crate::actions::name(action).into(), error });
    }
    drop(audio_cap);
    drop(privacy_on);
    drop(blocked);
    if let Some((file, at)) = ctl_rec.take() {
        // The session ended while the controller still recorded it.
        audit(AuditEvent::Recording { session: session.to_string(), file: format!("{file} (on the controller)"), seconds: at.elapsed().as_secs(), start: false });
    }
    if let Some(r) = rec {
        let name = r.file_name();
        let (path, took) = r.finish();
        if path.exists() {
            info!("recording saved: {}", path.display());
        }
        audit(AuditEvent::Recording { session: session.to_string(), file: name, seconds: took.as_secs(), start: false });
    }
    if !resized.is_empty() {
        // Put back the sizes the session changed.
        let _ = tokio::task::spawn_blocking(move || {
            for (d, (name, (w, h))) in resized {
                // By name, as the displays' order may have changed; but macOS
                // gives two alike displays one name.
                let r = if cfg!(target_os = "macos") { crate::resolution::set(d as usize, w, h) } else { crate::resolution::set_named(&name, w, h) };
                match r.map(|_| crate::leftovers::here().resized(&name, (w, h))) {
                    Ok(()) => info!("display {} back to {w}x{h}", d + 1),
                    Err(e) => warn!("putting display {} back to {w}x{h}: {e:#}", d + 1),
                }
            }
        })
        .await;
    }
    ctl.stop.store(true, Ordering::Release);
    drop(frame_rx);
    // Closing with some of what they sent still unread resets the link, and
    // they'd read of a network error instead of this. So it is read until they
    // hang up, on a task of its own: here, the session is over now.
    tokio::spawn(async move {
        // Both at once: they may not be reading while theirs goes unread.
        let bye = out.goodbye(Msg::Bye("session ended".into()));
        let (tx, ()) = tokio::join!(bye, let_them_hang_up(&mut rx));
        if let Some(mut tx) = tx {
            let _ = tokio::time::timeout(GOODBYE, tx.close()).await;
        }
    });
    if let Some(t) = capture_thread {
        let _ = tokio::task::spawn_blocking(move || t.join()).await;
    }
    result.map(|_| true).or_else(|e| if e.to_string().contains("closed") { Ok(true) } else { Err(e) })
}

/// Someone on the local network connected straight to this computer.
pub async fn run_direct(core: CoreRef, to_server: mpsc::UnboundedSender<ToServer>, tcp: tokio::net::TcpStream, peer: std::net::SocketAddr) {
    if locked_out(&core) {
        return;
    }
    let session = format!("direct-{}", &crypto::random_token()[..10]);
    let controller = Controller { id: None, name: peer.ip().to_string(), user: None, ip: peer.ip().to_string() };
    let started = Instant::now();
    let res = async {
        let (sink, stream) = transport::tcp_frames(tcp);
        let e = transport::handshake(sink, stream, &core.cfg().keypair, false, None).await?;
        serve(&core, &to_server, &session, &controller, None, (Permissions::ALL, Permissions::NONE), e, true).await
    };
    match res.await {
        Ok(true) => {
            let _ = to_server.send(ToServer::Audit(AuditEvent::SessionEnd { session: session.clone(), seconds: started.elapsed().as_secs() }));
            core.new_otp();
            info!("direct session from {peer} ended");
        }
        Ok(false) => {}
        Err(e) => warn!("direct session from {peer}: {e:#}"),
    }
    {
        let mut state = core.state.lock().unwrap();
        state.incoming.retain(|i| i.session != session);
        // Nor is anyone left to answer, however the session ended.
        state.asks.retain(|a| a.session != session);
    }
    core.changed();
}

/// Accept direct connections on the local network while `direct_access` is on.
pub async fn direct_listener(core: CoreRef, to_server: mpsc::UnboundedSender<ToServer>) {
    loop {
        let cfg = core.cfg();
        if !cfg.direct_on() {
            tokio::time::sleep(Duration::from_secs(2)).await;
            continue;
        }
        let port = cfg.direct_port;
        let listener = match bind_dual(port).await {
            Ok(l) => l,
            Err(e) => {
                warn!("direct access: can't listen on port {port}: {e}");
                tokio::time::sleep(Duration::from_secs(10)).await;
                continue;
            }
        };
        info!("direct access on port {port}");
        accept_while_on(&core, &to_server, listener, port).await;
        info!("direct access off");
    }
}

/// Serves who comes to `listener` for as long as direct access stays on at
/// `port`. That is asked for each of them, and every so often when nobody comes.
async fn accept_while_on(core: &CoreRef, to_server: &mpsc::UnboundedSender<ToServer>, listener: tokio::net::TcpListener, port: u16) {
    let on = || {
        let st = core.state.lock().unwrap();
        st.cfg.direct_on() && st.cfg.direct_port == port
    };
    // A clock of its own, which those who come don't start anew.
    let mut look = tokio::time::interval(Duration::from_secs(2));
    look.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    loop {
        tokio::select! {
            came = listener.accept() => {
                if !on() {
                    break;
                }
                match came {
                    Ok((tcp, peer)) => {
                        tokio::spawn(run_direct(core.clone(), to_server.clone(), tcp, peer));
                    }
                    Err(e) => {
                        warn!("direct access: {e}");
                        tokio::time::sleep(Duration::from_millis(200)).await;
                    }
                }
            }
            _ = look.tick() => {
                if !on() {
                    break;
                }
            }
        }
    }
}

/// Listen on IPv6 and IPv4 where the system allows both on one socket.
async fn bind_dual(port: u16) -> std::io::Result<tokio::net::TcpListener> {
    use socket2::{Domain, Protocol, Socket, Type};
    let v6 = (|| {
        let s = Socket::new(Domain::IPV6, Type::STREAM, Some(Protocol::TCP))?;
        s.set_only_v6(false)?;
        s.set_reuse_address(true)?;
        s.bind(&std::net::SocketAddr::from((std::net::Ipv6Addr::UNSPECIFIED, port)).into())?;
        s.listen(32)?;
        Ok::<_, std::io::Error>(s)
    })();
    let s = match v6 {
        Ok(s) => s,
        Err(_) => {
            let s = Socket::new(Domain::IPV4, Type::STREAM, Some(Protocol::TCP))?;
            s.set_reuse_address(true)?;
            s.bind(&std::net::SocketAddr::from((std::net::Ipv4Addr::UNSPECIFIED, port)).into())?;
            s.listen(32)?;
            s
        }
    };
    s.set_nonblocking(true)?;
    tokio::net::TcpListener::from_std(s.into())
}

/// Ask for a code from the authenticator app after the right password.
/// True once a code matches; false after too many wrong ones or a hang-up.
async fn two_factor(
    core: &CoreRef,
    tx: &mut transport::SecureSink,
    rx: &mut transport::SecureStream,
    key: &[u8],
    name: &str,
    from_id: Option<&str>,
    who: &str,
    to_server: &mpsc::UnboundedSender<ToServer>,
    ip: &str,
) -> Result<bool> {
    let mut wrong = false;
    for _ in 0..MAX_TRIES {
        tx.send(&Msg::TwoFactor { wrong }).await?;
        let Some(Msg::TwoFactorCode { code, trust }) = recv_timeout(rx, 150).await? else {
            return Ok(false);
        };
        let cfg = core.cfg();
        let Some(secret) = cfg.two_factor.as_deref() else { return Ok(true) };
        let now = recording::now_unix();
        if let Some(step) = orbitdesk_proto::totp::totp_verify(secret, &code, now, cfg.two_factor_step) {
            core.update_cfg(|c| {
                c.two_factor_step = step;
                if trust {
                    c.trust(key, name, from_id, now);
                }
            });
            info!("{who} passed the two-step check{}", if trust { " and is trusted now" } else { "" });
            return Ok(true);
        }
        wrong = true;
        core.state.lock().unwrap().failures.push(Instant::now());
        let _ = to_server.send(ToServer::Audit(AuditEvent::Alarm {
            kind: "wrong_2fa_code".into(),
            detail: format!("from {} ({ip})", from_id.unwrap_or("?")),
        }));
        if locked_out(core) {
            break;
        }
    }
    let refuse = Msg::AuthResult { ok: false, reason: Some("too many wrong codes".into()), perms: Permissions::NONE, displays: vec![], info: None };
    tx.send(&refuse).await?;
    Ok(false)
}

async fn recv_timeout(rx: &mut transport::SecureStream, secs: u64) -> Result<Option<Msg>> {
    tokio::time::timeout(Duration::from_secs(secs), rx.recv()).await.map_err(|_| anyhow!("peer timed out"))?
}

/// Waits, not for long, for the other side to close after being told it is
/// refused or over. That can be lost when this side closes first: what still
/// arrives here (more of an upload, or the relay's ping every 30 s) then resets
/// the link.
async fn let_them_hang_up(rx: &mut transport::SecureStream) {
    let gone = async { while let Ok(Some(_)) = rx.recv().await {} };
    let _ = tokio::time::timeout(Duration::from_secs(5), gone).await;
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The two ends of a session over a link that holds `room` bytes, so that
    /// what a machine's sockets hold plays no part.
    async fn linked(room: usize) -> (transport::Established, transport::Established) {
        let (ours, theirs) = tokio::io::duplex(room);
        let ((sink, stream), (their_sink, their_stream)) = (transport::io_frames(ours), transport::io_frames(theirs));
        let (our_key, their_key) = (crypto::KeyPair::generate(), crypto::KeyPair::generate());
        let (host, visitor) = tokio::join!(
            transport::handshake(sink, stream, &our_key, false, None),
            transport::handshake(their_sink, their_stream, &their_key, true, None),
        );
        (host.unwrap(), visitor.unwrap())
    }

    fn goodbye() -> Msg {
        Msg::Bye("session ended".into())
    }

    /// A recording made here keeps what was played while someone talked; the
    /// visitor isn't sent it.
    #[test]
    fn sound_with_a_voice_in_it_is_recorded_and_not_sent() {
        let dir = std::env::temp_dir().join(format!("orbitdesk-voice-sound-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let mut rec = recording::Recorder::create_named(&dir, "visitor", "visitor", true).unwrap();
        // Nothing is kept before a first full picture.
        rec.frame(2, 2, true, &[]);
        let sound = |voice| audio::Sound { data: vec![7], voice };
        assert_eq!(take_sound(sound(false), Some(&mut rec), true), Some(vec![7]));
        assert_eq!(take_sound(sound(true), Some(&mut rec), true), None);
        assert_eq!(take_sound(sound(false), Some(&mut rec), false), None);
        let (file, _) = rec.finish();
        let kept = recording::Recording::open(&file).unwrap().entries.iter().filter(|e| e.len == 1).count();
        assert_eq!(kept, 3);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// What a visitor who types `password` is told: refused, or let through
    /// to the second check, where this stops.
    async fn tries(core: &CoreRef, password: &str) -> &'static str {
        let (host, mut visitor) = linked(64 << 10).await;
        let (to_server, _heard) = mpsc::unbounded_channel();
        let core = core.clone();
        let serving = tokio::spawn(async move {
            let who = Controller { id: None, name: "test".into(), user: None, ip: "127.0.0.1".into() };
            let _ = serve(&core, &to_server, "s", &who, None, (Permissions::ALL, Permissions::NONE), host, true).await;
        });
        let hello = Msg::Hello { kind: SessionKind::Control, name: "test".into(), from_id: None, user: None, version: "0".into() };
        visitor.tx.send(&hello).await.unwrap();
        let Ok(Some(Msg::Challenge { salt, .. })) = visitor.rx.recv().await else { panic!("no challenge") };
        let proof = crypto::password_proof(&crypto::password_verifier(&salt, password), &visitor.handshake_hash);
        visitor.tx.send(&Msg::Auth { proof: Some(proof.to_vec()), ask_approval: false }).await.unwrap();
        let told = match visitor.rx.recv().await {
            Ok(Some(Msg::TwoFactor { .. })) => "second check",
            Ok(Some(Msg::AuthResult { ok: false, reason: Some(r), .. })) if r == "wrong password" => "wrong password",
            _ => "something else",
        };
        serving.abort();
        told
    }

    /// A password changed by the command line while this computer is shared:
    /// the old one is refused at the next try, and the new one is the one.
    #[tokio::test(flavor = "multi_thread")]
    async fn a_password_changed_by_a_command_counts_for_the_next_visitor() {
        let folder = std::env::temp_dir().join(format!("orbitdesk-password-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        let file = folder.join("config.json");
        let mut cfg = crate::config::Config::load_at(file.clone()).unwrap();
        cfg.set_permanent(Some("known to one"));
        cfg.two_factor = Some("JBSWY3DPEHPK3PXP".into());
        cfg.server = "ws://127.0.0.1:9".into();
        cfg.save().unwrap();
        let core = crate::core::Core::start_as(cfg, tokio::runtime::Handle::current(), false);
        assert_eq!(tries(&core, "known to one").await, "second check");

        let mut command = crate::config::Config::load_at(file).unwrap();
        command.set_permanent(Some("new"));
        command.save().unwrap();
        assert_eq!(tries(&core, "known to one").await, "wrong password");
        assert_eq!(tries(&core, "new").await, "second check");
        let _ = std::fs::remove_dir_all(folder);
    }

    /// A password changed while somebody is signed in, by a command or in the
    /// window, is for the next one: the session that is up stays up.
    #[tokio::test(flavor = "multi_thread")]
    async fn a_session_that_is_up_stays_up_when_the_password_is_changed() {
        let folder = std::env::temp_dir().join(format!("orbitdesk-stays-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        let file = folder.join("config.json");
        let mut cfg = crate::config::Config::load_at(file.clone()).unwrap();
        cfg.set_permanent(Some("first"));
        cfg.server = "ws://127.0.0.1:9".into();
        cfg.save().unwrap();
        let core = crate::core::Core::start_as(cfg, tokio::runtime::Handle::current(), false);

        // Signed in to send files: neither the screen nor the clipboard.
        let (host, mut visitor) = linked(64 << 10).await;
        let (to_server, _heard) = mpsc::unbounded_channel();
        let serving = tokio::spawn({
            let core = core.clone();
            async move {
                let who = Controller { id: None, name: "test".into(), user: None, ip: "127.0.0.1".into() };
                let _ = serve(&core, &to_server, "s", &who, None, (Permissions::ALL, Permissions::NONE), host, true).await;
            }
        });
        let hello = Msg::Hello { kind: SessionKind::FileTransfer, name: "test".into(), from_id: None, user: None, version: "0".into() };
        visitor.tx.send(&hello).await.unwrap();
        let Ok(Some(Msg::Challenge { salt, .. })) = visitor.rx.recv().await else { panic!("no challenge") };
        let proof = crypto::password_proof(&crypto::password_verifier(&salt, "first"), &visitor.handshake_hash);
        visitor.tx.send(&Msg::Auth { proof: Some(proof.to_vec()), ask_approval: false }).await.unwrap();
        assert!(matches!(visitor.rx.recv().await, Ok(Some(Msg::AuthResult { ok: true, .. }))));

        let mut command = crate::config::Config::load_at(file).unwrap();
        command.set_permanent(Some("second"));
        command.save().unwrap();
        core.reread_cfg();
        assert_eq!(core.cfg().permanent, command.permanent);
        // Past the watcher's next look, it still answers.
        tokio::time::sleep(Duration::from_secs(1)).await;
        visitor.tx.send(&Msg::Ping(7)).await.unwrap();
        let answered = async {
            loop {
                match visitor.rx.recv().await {
                    Ok(Some(Msg::Pong(7))) => break true,
                    Ok(Some(Msg::Bye(_))) | Ok(None) | Err(_) => break false,
                    Ok(Some(_)) => {}
                }
            }
        };
        assert!(tokio::time::timeout(Duration::from_secs(5), answered).await.unwrap(), "the session ended");
        serving.abort();
        let _ = std::fs::remove_dir_all(folder);
    }

    /// Direct access switched off counts at once, however often somebody knocks
    /// at the port.
    #[tokio::test(flavor = "multi_thread")]
    async fn direct_access_goes_off_however_often_somebody_knocks() {
        // Loopback only: listening on every address asks the firewall.
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let cfg: crate::config::Config = serde_json::from_value(serde_json::json!({
            "server": "ws://127.0.0.1:9", "uuid": "u", "secret": "s",
            "keypair": crypto::KeyPair::generate(), "salt": [1, 2],
            "direct_access": true, "direct_port": addr.port(), "lan_discovery": false, "punch": false,
        }))
        .unwrap();
        // Shares nothing, so the engine opens no port of its own.
        let core = crate::core::Core::start_as(cfg, tokio::runtime::Handle::current(), false);
        let (to_server, _heard) = mpsc::unbounded_channel();
        let listening = tokio::spawn({
            let core = core.clone();
            async move { accept_while_on(&core, &to_server, listener, addr.port()).await }
        });
        // Much faster than the look that nobody's coming leaves to it.
        let knocking = tokio::spawn(async move {
            loop {
                let _ = tokio::net::TcpStream::connect(addr).await;
                tokio::time::sleep(Duration::from_millis(50)).await;
            }
        });
        tokio::time::sleep(Duration::from_millis(500)).await;
        assert!(!listening.is_finished(), "on, and listening");
        core.state.lock().unwrap().cfg.direct_access = false;
        // At the next one who comes, not at the next look.
        tokio::time::timeout(Duration::from_secs(1), listening).await.expect("still listening").unwrap();
        knocking.abort();
        let after = tokio::time::timeout(Duration::from_secs(3), tokio::net::TcpStream::connect(addr)).await;
        assert!(!matches!(after, Ok(Ok(_))), "the port is still open");
    }

    /// With nobody reading, the goodbye is given its time and the link is then
    /// dropped without it.
    #[tokio::test]
    async fn a_goodbye_is_not_waited_for_beyond_its_time() {
        let (host, mut visitor) = linked(64 << 10).await;
        let transport::Established { tx, rx, .. } = host;
        let out = Out::start(tx);
        out.send(Msg::TermData(vec![0; 1 << 20])).unwrap();
        // It is under way, and stuck.
        tokio::time::sleep(Duration::from_millis(100)).await;
        assert_eq!(out.unsent(), 1);
        let since = Instant::now();
        assert!(out.goodbye(goodbye()).await.is_none(), "the goodbye got through");
        assert!(since.elapsed() >= GOODBYE && since.elapsed() < GOODBYE + Duration::from_secs(10));
        drop(rx);
        // What did arrive ends without one.
        let rest = async {
            while let Ok(Some(m)) = visitor.rx.recv().await {
                assert!(!matches!(m, Msg::Bye(_)), "the goodbye was sent after all");
            }
        };
        tokio::time::timeout(Duration::from_secs(10), rest).await.expect("the link is still up");
    }

    /// One who does read gets the goodbye ahead of what was still waiting.
    #[tokio::test]
    async fn a_goodbye_goes_ahead_of_what_still_waits() {
        let (host, mut visitor) = linked(64 << 10).await;
        let out = Out::start(host.tx);
        for _ in 0..4 {
            out.send(Msg::TermData(vec![0; 1 << 18])).unwrap();
        }
        let heard = async {
            let mut before = 0;
            loop {
                match visitor.rx.recv().await {
                    Ok(Some(Msg::Bye(_))) => break before,
                    Ok(Some(_)) => before += 1,
                    other => panic!("no goodbye: {:?}", other.map(|_| ())),
                }
            }
        };
        let (link, before) = tokio::join!(out.goodbye(goodbye()), heard);
        assert!(link.is_some());
        assert!(before < 4, "all that waited was sent first");
    }

    /// Copied files are a clipboard and a file transfer both: without the
    /// clipboard the ones under way stop and leave no part behind, while a file
    /// sent or fetched by hand goes on.
    #[test]
    fn copied_files_stop_with_the_clipboard() {
        const THEIRS: u32 = 0x8000_0001;
        let dir = std::env::temp_dir().join(format!("orbitdesk-copied-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let mut uploads = crate::files::Receiver::default();
        for (xfer, name) in [(1, "by hand"), (THEIRS, "copied")] {
            uploads.expect(xfer, dir.clone(), None);
            uploads.handle(Msg::FileStart { xfer, path: name.into(), size: 2 });
            uploads.handle(Msg::FileChunk { xfer, data: vec![1] });
        }
        let mut copied_in = HashMap::from([(THEIRS, dir.clone())]);
        let ours = HOST_COPIES + 1;
        let mut downloads: HashMap<u32, std::sync::Arc<crate::files::Progress>> = HashMap::from([(2, Default::default()), (ours, Default::default())]);
        let going = downloads[&ours].clone();

        let perms = Permissions { clipboard: false, ..Permissions::ALL };
        let said = stop_transfers(perms, &mut downloads, &mut uploads, &mut copied_in);

        let over = |xfer| Msg::TransferDone { xfer, error: Some(NO_FILES.into()) };
        assert_eq!(said, [over(ours), Msg::FileError { xfer: THEIRS, msg: NO_FILES.into() }, over(THEIRS)]);
        assert!(going.cancel.load(Ordering::Relaxed), "still being read");
        assert_eq!(downloads.keys().collect::<Vec<_>>(), [&2]);
        assert_eq!(uploads.expected(), [1]);
        let part = |name: &str| dir.join(format!("{name}.orbitdesk-part"));
        assert!(part("by hand").exists() && !part("copied").exists() && !dir.join("copied").exists());
        drop(uploads);
        let _ = std::fs::remove_dir_all(&dir);
    }
}

/// Whether this computer's screen is shared through the Wayland portal.
fn wayland_screen() -> bool {
    #[cfg(target_os = "linux")]
    return crate::wayland::active();
    #[cfg(not(target_os = "linux"))]
    false
}
