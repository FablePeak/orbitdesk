//! hands <ip:port> <password> [terminal]
//!
//! Commands, a line each: move x y | down left|right|middle|back|forward | up ... | key cmd|shift|ctrl|alt|enter|backspace|left|<letter> down|up | text <words> | clip <words> | scroll n | show n |
//! res n w h | follow on|window|off | clip-image <file.png> | block on|off | bye | gone (the connection is cut without a word)
//! With `terminal` it is a visitor's terminal: type <words> | enter | ctrl-c | bye | gone; what the shell prints comes as lines "shell ...".
//! It prints a line for whatever is new: picture, cursor, displays, follow, action, ended.
use anyhow::{bail, Result};
use orbitdesk_proto::{
    crypto,
    msg::{Key, MouseButton, Msg, RemoteAction, SessionKind},
    transport,
};
use tokio::io::AsyncBufReadExt;

#[tokio::main]
async fn main() -> Result<()> {
    let a: Vec<String> = std::env::args().collect();
    let tcp = tokio::net::TcpStream::connect(&a[1]).await?;
    let (sink, stream) = transport::tcp_frames(tcp);
    let kp = crypto::KeyPair::generate();
    let mut e = transport::handshake(sink, stream, &kp, true, None).await?;
    e.tx.send(&Msg::Hello { kind: if a.iter().any(|a| a == "terminal") { SessionKind::Terminal } else { SessionKind::Control }, name: "hands".into(), from_id: None, user: None, version: "0.0.0".into() }).await?;
    let salt = match e.rx.recv().await? {
        Some(Msg::Challenge { salt, .. }) => salt,
        m => bail!("no challenge: {m:?}"),
    };
    let proof = crypto::password_proof(&crypto::password_verifier(&salt, &a[2]), &e.handshake_hash).to_vec();
    e.tx.send(&Msg::Auth { proof: Some(proof), ask_approval: false }).await?;
    match e.rx.recv().await? {
        Some(Msg::AuthResult { ok: true, displays, .. }) => println!("connected {displays:?}"),
        m => bail!("not let in: {m:?}"),
    }
    e.rx.set_max_message(orbitdesk_proto::secure::MAX_MESSAGE);
    let (mut tx, mut rx) = (e.tx, e.rx);
    let (out, mut go) = tokio::sync::mpsc::unbounded_channel::<Msg>();
    let acks = out.clone();
    tokio::spawn(async move {
        let mut last = (0u8, 0, 0);
        loop {
            match rx.recv().await {
                Ok(Some(Msg::Frame { seq, display, width, height, .. } | Msg::Video { seq, display, width, height, .. })) => {
                    let _ = acks.send(Msg::FrameAck { seq });
                    if last != (display, width, height) {
                        last = (display, width, height);
                        println!("picture {display} {width} {height}");
                    }
                }
                Ok(Some(Msg::Cursor { x, y, visible })) => println!("cursor {x} {y} {visible}"),
                Ok(Some(Msg::FollowDisplay(d))) => println!("follow {d}"),
                Ok(Some(Msg::Displays(d))) => println!("displays {d:?}"),
                Ok(Some(Msg::Ping(n))) => {
                    let _ = acks.send(Msg::Pong(n));
                }
                Ok(Some(m @ (Msg::ActionDone { .. } | Msg::Bye(_)))) => println!("said {m:?}"),
                Ok(Some(Msg::TermData(b))) => println!("shell {}", String::from_utf8_lossy(&b).escape_debug()),
                Ok(Some(Msg::Clipboard(t))) => println!("clipboard {t}"),
                Ok(Some(Msg::ClipboardImage { png, more })) => println!("clipboard-image {} {more} {:02x?}", png.len(), &png[..8.min(png.len())]),
                Ok(Some(m @ Msg::TermExit { .. })) => println!("said {m:?}"),
                Ok(Some(_)) => {}
                r => {
                    println!("ended {r:?}");
                    std::process::exit(0);
                }
            }
        }
    });
    if a.iter().any(|a| a == "terminal") {
        tx.send(&Msg::TermSize { cols: 100, rows: 30 }).await?;
    }
    let mut lines = tokio::io::BufReader::new(tokio::io::stdin()).lines();
    loop {
        tokio::select! {
            Some(m) = go.recv() => tx.send(&m).await?,
            l = lines.next_line() => {
                let Some(l) = l? else { return Ok(()) };
                let w: Vec<&str> = l.split_whitespace().collect();
                let n = |i: usize| w.get(i).and_then(|s| s.parse::<i32>().ok()).unwrap_or(0);
                let m = match w.first().copied() {
                    Some("move") => Msg::MouseMove { x: n(1), y: n(2) },
                    Some(d @ ("down" | "up")) => Msg::MouseButton {
                        button: match w.get(1).copied() { Some("right") => MouseButton::Right, Some("middle") => MouseButton::Middle, Some("back") => MouseButton::Back, Some("forward") => MouseButton::Forward, _ => MouseButton::Left },
                        down: d == "down",
                    },
                    Some("key") => Msg::Key {
                        key: match w.get(1).copied() { Some("cmd") => Key::Meta, Some("shift") => Key::Shift, Some("ctrl") => Key::Control, Some("enter") => Key::Enter, Some("backspace") => Key::Backspace, Some("left") => Key::Left, Some("right") => Key::Right, Some("space") => Key::Space, Some(c) if c.chars().count() == 1 => Key::Char(c.chars().next().unwrap()), _ => Key::Alt },
                        down: w.get(2) == Some(&"down"),
                    },
                    Some("clip") => Msg::Clipboard(l["clip ".len()..].to_string()),
                    Some("type") => Msg::TermData(l["type ".len()..].as_bytes().to_vec()),
                    Some("enter") => Msg::TermData(b"\r".to_vec()),
                    Some("ctrl-c") => Msg::TermData(vec![3]),
                    Some("text") => Msg::Text(l["text ".len()..].to_string()),
                    Some("scroll") => Msg::Scroll { dx: 0, dy: n(1) },
                    Some("show") => Msg::SelectDisplay(n(1) as u8),
                    Some("res") => Msg::SetResolution { display: n(1) as u8, width: n(2) as u32, height: n(3) as u32 },
                    Some("follow") => Msg::SetFollow { cursor: w.get(1) == Some(&"on"), window: w.get(1) == Some(&"window") },
                    Some("clip-image") => Msg::ClipboardImage { png: std::fs::read(l["clip-image ".len()..].trim())?, more: false },
                    Some("block") => Msg::Action(if w.get(1) == Some(&"on") { RemoteAction::BlockInputOn } else { RemoteAction::BlockInputOff }),
                    Some("bye") => {
                        tx.send(&Msg::Bye("done".into())).await?;
                        tokio::time::sleep(std::time::Duration::from_millis(300)).await;
                        return Ok(());
                    }
                    Some("gone") => std::process::exit(0),
                    _ => { println!("unknown: {l}"); continue }
                };
                tx.send(&m).await?;
            }
        }
    }
}
