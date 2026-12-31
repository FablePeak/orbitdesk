//! The whole app, run headless on a desktop, for the tests of its screens.

use std::sync::atomic::Ordering;
use std::sync::{Arc, LazyLock, Mutex};
use std::time::Instant;

use futures_util::{SinkExt, StreamExt};
use nsh_core::platform::Os;
use nsh_engine::{EngineConfig, Root};
use nsh_testing::Headless;
use orbitdesk_proto::msg::{Permissions, SessionKind};
use orbitdesk_proto::rendezvous::{EmailOffer, FromServer, LoginResult, ToServer};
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
    let core = Core::start_as(cfg, RUNTIME.handle().clone(), false);
    // As the command line has it: the app asks GitHub for nothing.
    core.ui.store(false, Ordering::Relaxed);
    core
}

/// Someone is controlling this computer, with leave to change its settings or
/// without. The screens hear of it once the engine says so (`core.changed()`).
pub fn controlled(core: &CoreRef, remote_config: bool) {
    let perms = Permissions { remote_config, ..Permissions::ALL };
    // Nobody reads the other end: what is said to them goes nowhere.
    let (to_peer, _) = tokio::sync::mpsc::unbounded_channel();
    core.state.lock().unwrap().incoming.push(Incoming {
        session: "test".into(),
        who: "Visitor (123 456 789)".into(),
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
        call: Call::None,
    });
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
    let listener = RUNTIME.block_on(tokio::net::TcpListener::bind("127.0.0.1:0")).unwrap();
    let url = format!("ws://{}", listener.local_addr().unwrap());
    RUNTIME.spawn(async move {
        while let Ok((tcp, _)) = listener.accept().await {
            tokio::spawn(answer(tcp));
        }
    });
    url
}

async fn answer(tcp: tokio::net::TcpStream) {
    let Ok(mut socket) = tokio_tungstenite::accept_async(tcp).await else { return };
    while let Some(Ok(message)) = socket.next().await {
        let Message::Binary(bytes) = message else { continue };
        let Ok(asked) = orbitdesk_proto::decode::<ToServer>(&bytes) else { continue };
        let reply = match asked {
            ToServer::Hello { .. } => FromServer::HelloOk { account: None },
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
            _ => continue,
        };
        let Ok(bytes) = orbitdesk_proto::encode(&reply) else { break };
        if socket.send(Message::Binary(bytes.into())).await.is_err() {
            break;
        }
    }
}
