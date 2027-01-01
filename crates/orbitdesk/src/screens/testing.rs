//! The whole app, run headless on a desktop, for the tests of its screens.

use std::sync::atomic::Ordering;
use std::sync::{Arc, LazyLock, Mutex};
use std::time::Instant;

use futures_util::{SinkExt, StreamExt};
use nsh_core::platform::Os;
use nsh_engine::{EngineConfig, Root};
use nsh_testing::Headless;
use orbitdesk_proto::msg::{Msg, Permissions, SessionKind};
use orbitdesk_proto::rendezvous::{EmailOffer, FromServer, LoginResult, ToServer};
use tokio::sync::mpsc::{UnboundedReceiver, UnboundedSender, unbounded_channel};
use tokio_tungstenite::tungstenite::Message;

use crate::config::{Config, Peer};
use crate::core::{Call, Core, CoreRef, Incoming};

static RUNTIME: LazyLock<tokio::runtime::Runtime> = LazyLock::new(|| {
    tokio::runtime::Builder::new_multi_thread().worker_threads(2).enable_all().build().unwrap()
});

/// Nothing answers here.
pub const NOWHERE: &str = "ws://127.0.0.1:9";

/// An engine that shares nothing and speaks English, with one computer it has
/// been to; `set` changes its settings before it starts.
pub fn core(server: &str, set: impl FnOnce(&mut Config)) -> CoreRef {
    core_on(RUNTIME.handle().clone(), server, set)
}

/// A host on a runtime of its own, never shut down: a worker of it that never
/// comes back fails the test at hand and stops no other.
pub fn host_apart() -> CoreRef {
    let rt = tokio::runtime::Builder::new_multi_thread().worker_threads(2).enable_all().build().unwrap();
    core_on(Box::leak(Box::new(rt)).handle().clone(), NOWHERE, |_| {})
}

/// A caller on a runtime of its own with one worker, so that a test can stop
/// it dead, as a program that hangs does.
pub fn visitor_apart() -> CoreRef {
    let rt = tokio::runtime::Builder::new_multi_thread().worker_threads(1).enable_all().build().unwrap();
    core_on(Box::leak(Box::new(rt)).handle().clone(), NOWHERE, |_| {})
}

pub fn core_on(rt: tokio::runtime::Handle, server: &str, set: impl FnOnce(&mut Config)) -> CoreRef {
    core_as(rt, server, false, set)
}

/// An engine that shares this computer, and opens no port for it.
pub fn sharing(set: impl FnOnce(&mut Config)) -> CoreRef {
    core_as(RUNTIME.handle().clone(), NOWHERE, true, |c| {
        c.direct_access = false;
        c.lan_discovery = false;
        set(c);
    })
}

/// An engine whose settings are in a file that other programs write to, as the
/// command line does to the app's.
pub fn following(cfg: Config) -> CoreRef {
    let core = Core::start_as(cfg, RUNTIME.handle().clone(), false);
    core.ui.store(false, Ordering::Relaxed);
    core
}

fn core_as(rt: tokio::runtime::Handle, server: &str, host: bool, set: impl FnOnce(&mut Config)) -> CoreRef {
    let mut cfg: Config = serde_json::from_value(serde_json::json!({
        "server": server, "uuid": "u", "secret": "s",
        "keypair": orbitdesk_proto::crypto::KeyPair::generate(), "salt": [1, 2]
    }))
    .unwrap();
    cfg.language = "en".into();
    cfg.check_updates = false;
    cfg.recent = vec!["987654321".into()];
    cfg.peers.insert("987654321".into(), Peer { alias: "Office PC".into(), ..Default::default() });
    set(&mut cfg);
    let core = Core::start_as(cfg, rt, host);
    // As the command line has it: the app asks GitHub for nothing.
    core.ui.store(false, Ordering::Relaxed);
    core
}

/// Someone is controlling this computer, with leave to change its settings or
/// without. The screens hear of it once the engine says so (`core.changed()`).
/// What is returned hears what is said to them.
pub fn controlled(core: &CoreRef, remote_config: bool) -> UnboundedReceiver<Msg> {
    let perms = Permissions { remote_config, ..Permissions::ALL };
    visiting(core, "test", "Visitor (123 456 789)", perms)
}

/// One more visitor, let in.
pub fn visiting(core: &CoreRef, session: &str, who: &str, perms: Permissions) -> UnboundedReceiver<Msg> {
    let (to_peer, said) = unbounded_channel();
    core.state.lock().unwrap().admit(Incoming {
        session: session.into(),
        who: who.into(),
        user: None,
        kind: SessionKind::Control,
        cancel: Arc::new(tokio::sync::Notify::new()),
        to_peer,
        chat: Vec::new(),
        perms: Arc::new(Mutex::new(perms)),
        allowed: Permissions::ALL,
        started: Instant::now(),
        privacy: false,
        blocked: false,
        recording: false,
        host_recording: false,
        visitor: Vec::new(),
        serving: false,
        lock_at_end: false,
        call: Call::None,
    });
    said
}

/// `root` on a desktop, where it has windows, at the size the design is for.
pub fn desktop(root: Root) -> Headless {
    let mut config = EngineConfig::new(root);
    config.environment.os = Os::Windows;
    config.viewport = nsh_core::geometry::size(nsh_core::geometry::px(1120.0), nsh_core::geometry::px(720.0));
    Headless::start(config).unwrap()
}

/// The app over `core`, at Home.
pub fn start(core: CoreRef) -> Headless {
    let mut app = desktop(crate::screens::root(core));
    app.wait_for("remote-id").unwrap();
    app
}

/// Goes to the place the rail calls `name`.
pub fn go(app: &mut Headless, name: &str) {
    app.press(&format!("text:{name}")).unwrap();
    app.settle();
}

/// The code that signs in, and the authenticator's after it.
pub const MAIL_CODE: &str = "246810";
pub const APP_CODE: &str = "135790";
/// The password that goes with the name "someone".
pub const PASSWORD: &str = "headless-only";

/// A server that signs in and changes IDs: what the screens ask of one in
/// these tests. Returns its address.
pub fn sign_in_server() -> String {
    sign_in_server_telling(unbounded_channel().0)
}

/// The same, passing on to `heard` what it is asked.
pub fn sign_in_server_telling(heard: UnboundedSender<ToServer>) -> String {
    let listener = RUNTIME.block_on(tokio::net::TcpListener::bind("127.0.0.1:0")).unwrap();
    let url = format!("ws://{}", listener.local_addr().unwrap());
    RUNTIME.spawn(async move {
        while let Ok((tcp, _)) = listener.accept().await {
            tokio::spawn(answer(tcp, heard.clone()));
        }
    });
    url
}

async fn answer(tcp: tokio::net::TcpStream, heard: UnboundedSender<ToServer>) {
    let Ok(mut socket) = tokio_tungstenite::accept_async(tcp).await else { return };
    while let Some(Ok(message)) = socket.next().await {
        let Message::Binary(bytes) = message else { continue };
        let Ok(asked) = orbitdesk_proto::decode::<ToServer>(&bytes) else { continue };
        if let Ok(copy) = orbitdesk_proto::decode::<ToServer>(&bytes) {
            let _ = heard.send(copy);
        }
        let reply = match asked {
            // Signed in already, if it shows the token.
            ToServer::Hello { account_token, .. } => {
                FromServer::HelloOk { account: account_token.map(|_| "someone".into()) }
            }
            ToServer::SetAccount { .. } => FromServer::Account { account: None },
            // A browser sign-in nobody has finished.
            ToServer::SsoPoll { req, .. } => FromServer::SsoPolled { req, result: None },
            // Someone whose password takes a while to check.
            ToServer::Login { req, username, .. } if username == "slow" => {
                tokio::time::sleep(std::time::Duration::from_millis(500)).await;
                let result = LoginResult::Ok { token: "t".into(), account: "slow".into() };
                FromServer::LoginResult { req, result }
            }
            ToServer::SsoProviders { req } => FromServer::SsoProviders { req, providers: Vec::new() },
            ToServer::SignInOptions { req } => {
                FromServer::SignInOptions { req, email: Some(EmailOffer { create: true, open: true }) }
            }
            ToServer::EmailSignIn { req, code, totp, .. } => {
                let result = match (code.as_deref(), totp.as_deref()) {
                    (None, _) => LoginResult::NeedEmailCode { to: "a***@example.com".into() },
                    (Some(MAIL_CODE), None) => LoginResult::NeedCode,
                    (Some(MAIL_CODE), Some(APP_CODE)) => {
                        LoginResult::Ok { token: "t".into(), account: "someone".into() }
                    }
                    _ => LoginResult::Failed("Wrong code".into()),
                };
                FromServer::LoginResult { req, result }
            }
            ToServer::Login { req, username, password, code } => {
                let result = match (username.as_str(), password.as_str(), code.as_deref()) {
                    ("someone", PASSWORD, Some(APP_CODE)) => {
                        LoginResult::Ok { token: "t".into(), account: "someone".into() }
                    }
                    ("someone", PASSWORD, _) => LoginResult::NeedCode,
                    _ => LoginResult::Failed("Wrong password".into()),
                };
                FromServer::LoginResult { req, result }
            }
            ToServer::ChangeId { new_id } => FromServer::IdChanged { id: new_id },
            ToServer::Ping(n) => FromServer::Pong(n),
            _ => continue,
        };
        let Ok(bytes) = orbitdesk_proto::encode(&reply) else { break };
        if socket.send(Message::Binary(bytes.into())).await.is_err() {
            break;
        }
    }
}
