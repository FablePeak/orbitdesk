//! bench paint <secs> <fps>                          a busy picture with a clock in its corner, on $DISPLAY
//! bench watch <ip:port> <password> <secs> [jpeg|h264] [fps] [sound] [get=<path>]
//!                                                   a session that reads: pictures, delay, sound
//! bench hang <ip:port> <password> <kind> [after=<secs>] [more]
//!                                                   a visitor that stops reading, and stays
//! bench stall <ip:port> <password> <host:port> [privacy] [block]
//!                                                   sends into a tunnel whose far end doesn't read
use anyhow::{bail, Result};
use orbitdesk_proto::{
    crypto,
    msg::{Msg, RemoteAction, SessionKind, VideoCodec},
    transport::{self, SecureSink, SecureStream},
};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

fn now_ms() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_millis() as u64
}

/// The clock: 16 squares of 16 pixels at the top left, one bit of the time in milliseconds each.
const BITS: usize = 16;
const SIDE: usize = 16;

async fn connect(addr: &str, pw: &str, kind: SessionKind) -> Result<(SecureSink, SecureStream)> {
    let tcp = tokio::net::TcpStream::connect(addr).await?;
    let (sink, stream) = transport::tcp_frames(tcp);
    let kp = crypto::KeyPair::generate();
    let mut e = transport::handshake(sink, stream, &kp, true, None).await?;
    e.tx.send(&Msg::Hello { kind, name: "bench".into(), from_id: None, user: None, version: "0.0.0".into() }).await?;
    let salt = match e.rx.recv().await? {
        Some(Msg::Challenge { salt, .. }) => salt,
        m => bail!("no challenge: {m:?}"),
    };
    let proof = crypto::password_proof(&crypto::password_verifier(&salt, pw), &e.handshake_hash).to_vec();
    e.tx.send(&Msg::Auth { proof: Some(proof), ask_approval: false }).await?;
    match e.rx.recv().await? {
        Some(Msg::AuthResult { ok: true, .. }) => {}
        m => bail!("not let in: {m:?}"),
    }
    e.rx.set_max_message(orbitdesk_proto::secure::MAX_MESSAGE);
    Ok((e.tx, e.rx))
}

fn pct(v: &mut [f64], p: f64) -> f64 {
    if v.is_empty() {
        return -1.0;
    }
    v.sort_by(|a, b| a.total_cmp(b));
    (v[((v.len() - 1) as f64 * p).round() as usize] * 10.0).round() / 10.0
}

/// Reads the clock out of the tile that holds the top left corner.
fn clock(jpeg: &[u8]) -> Option<u64> {
    let mut d = jpeg_decoder::Decoder::new(jpeg);
    let px = d.decode().ok()?;
    let i = d.info()?;
    let (w, h) = (i.width as usize, i.height as usize);
    let n = match i.pixel_format {
        jpeg_decoder::PixelFormat::L8 => 1,
        jpeg_decoder::PixelFormat::RGB24 => 3,
        _ => return None,
    };
    if w < BITS * SIDE || h < SIDE {
        return None;
    }
    let mut v = 0u64;
    for b in 0..BITS {
        let p = px[((SIDE / 2) * w + b * SIDE + SIDE / 2) * n] as u32;
        v = v << 1 | (p > 128) as u64;
    }
    Some(v)
}

async fn watch(a: &[String]) -> Result<()> {
    let secs: f64 = a[2].parse()?;
    let has = |w: &str| a.iter().any(|x| x == w);
    let fps: u16 = a.iter().skip(3).find_map(|x| x.parse().ok()).unwrap_or(30);
    let (mut tx, mut rx) = connect(&a[0], &a[1], SessionKind::Control).await?;
    let h264 = has("h264");
    tx.send(&Msg::SetCodec(if h264 { VideoCodec::H264 } else { VideoCodec::Jpeg })).await?;
    tx.send(&Msg::SetQuality { quality: 70, fps }).await?;
    if has("sound") {
        tx.send(&Msg::AudioOn(true)).await?;
    }
    let get = a.iter().find_map(|x| x.strip_prefix("get=")).map(String::from);
    // What comes before this isn't counted.
    let warm = Instant::now() + Duration::from_millis(1500);
    let end = warm + Duration::from_secs_f64(secs);
    let mut tick = tokio::time::interval(Duration::from_millis(50));
    let (mut frames, mut bytes, mut file, mut started) = (0u32, 0u64, 0u64, None);
    let (mut age, mut rtt, mut gaps) = (Vec::new(), Vec::new(), Vec::new());
    let (mut last_audio, mut last_seq, mut lost, mut packets) = (None::<Instant>, None::<u32>, 0u32, 0u32);
    let mut file_took = None;
    let mut slow: Vec<String> = Vec::new();
    let mut asked = get.is_none();
    let t0 = Instant::now();
    while Instant::now() < end {
        tokio::select! {
            _ = tick.tick() => {
                if !asked && Instant::now() > warm {
                    asked = true;
                    started = Some(Instant::now());
                    tx.send(&Msg::Download { xfer: 1, path: get.clone().unwrap() }).await?;
                }
                tx.send(&Msg::Ping(t0.elapsed().as_micros() as u64)).await?;
            }
            m = rx.recv() => {
                let Some(m) = m? else { bail!("the host closed the session") };
                let counts = Instant::now() > warm;
                match m {
                    Msg::Frame { seq, tiles, .. } => {
                        if let Some(t) = tiles.iter().find(|t| t.x == 0 && t.y == 0) {
                            if let (Some(c), true) = (clock(&t.jpeg), counts) {
                                let d = (now_ms() & 0xffff).wrapping_sub(c) & 0xffff;
                                if d < 30000 { age.push(d as f64) }
                            }
                        }
                        tx.send(&Msg::FrameAck { seq }).await?;
                        if counts {
                            frames += 1;
                            bytes += tiles.iter().map(|t| t.jpeg.len() as u64).sum::<u64>();
                        }
                    }
                    Msg::Video { seq, data, .. } => {
                        tx.send(&Msg::FrameAck { seq }).await?;
                        if counts {
                            frames += 1;
                            bytes += data.len() as u64;
                        }
                    }
                    Msg::Pong(n) => if counts {
                        let ms = (t0.elapsed().as_micros() as u64 - n) as f64 / 1000.0;
                        if ms > 300.0 { slow.push(format!("{:.2}s:{ms:.0}", n as f64 / 1e6)) }
                        rtt.push(ms);
                    },
                    Msg::Audio { seq, .. } => if counts {
                        packets += 1;
                        if let Some(l) = last_audio { gaps.push((Instant::now() - l).as_secs_f64() * 1000.0) }
                        if let Some(s) = last_seq { lost += seq.wrapping_sub(s).wrapping_sub(1) }
                        last_audio = Some(Instant::now());
                        last_seq = Some(seq);
                    },
                    Msg::AudioUnavailable(e) => eprintln!("no sound: {e}"),
                    Msg::FileChunk { data, .. } => file += data.len() as u64,
                    Msg::TransferDone { .. } => {
                        slow.push(format!("{:.2}s:file", t0.elapsed().as_secs_f64()));
                        file_took = started.map(|s| s.elapsed().as_secs_f64());
                        // One file after another, as long as it is watched.
                        tx.send(&Msg::Download { xfer: 1, path: get.clone().unwrap() }).await?;
                    }
                    _ => {}
                }
            }
        }
    }
    let _ = tx.send(&Msg::Bye("done".into())).await;
    if slow.iter().any(|s| !s.ends_with("file")) { eprintln!("slow answers (when sent:ms) and files done: {}", slow.join(" ")) }
    println!(
        "{{\"fps\": {:.2}, \"mbit\": {:.1}, \"age50\": {}, \"age95\": {}, \"age_max\": {}, \"rtt50\": {}, \"rtt95\": {}, \"rtt99\": {}, \"rtt_max\": {}, \"audio\": {packets}, \"audio_lost\": {lost}, \"gap50\": {}, \"gap99\": {}, \"gap_max\": {}, \"file_mb_s\": {:.1}, \"first_file_s\": {:.2}}}",
        frames as f64 / secs, bytes as f64 * 8.0 / 1e6 / secs,
        pct(&mut age, 0.5), pct(&mut age, 0.95), pct(&mut age, 1.0),
        pct(&mut rtt, 0.5), pct(&mut rtt, 0.95), pct(&mut rtt, 0.99), pct(&mut rtt, 1.0),
        pct(&mut gaps, 0.5), pct(&mut gaps, 0.99), pct(&mut gaps, 1.0),
        file as f64 / 1e6 / secs, file_took.unwrap_or(-1.0)
    );
    Ok(())
}

fn say(s: &str) {
    println!("{} {s}", now_ms());
    use std::io::Write;
    let _ = std::io::stdout().flush();
}

/// Stays connected without reading. `tx` is kept, so the connection stays open.
async fn never_reads(mut tx: SecureSink, rx: SecureStream, a: &[String]) -> Result<()> {
    say("stopped reading");
    let flood = a.iter().any(|x| x == "flood");
    loop {
        // Still says something now and then, as a program does whose reading side is stuck.
        let r = tokio::time::timeout(Duration::from_secs(2), tx.send(&Msg::Ping(1))).await;
        match r {
            Ok(Err(e)) => {
                say(&format!("the connection is gone: {e:#}"));
                break;
            }
            Err(_) => say("sending is stuck as well"),
            _ => {}
        }
        if !flood {
            tokio::time::sleep(Duration::from_millis(500)).await;
        }
    }
    drop(rx);
    Ok(())
}

async fn hang(a: &[String]) -> Result<()> {
    let kind = match a[2].as_str() {
        "control" => SessionKind::Control,
        "view" => SessionKind::View,
        "files" | "upload" => SessionKind::FileTransfer,
        "tunnel" => SessionKind::Tunnel,
        "terminal" => SessionKind::Terminal,
        "camera" => SessionKind::Camera,
        k => bail!("no kind {k}"),
    };
    let arg = |n: &str| a.iter().find_map(|x| x.strip_prefix(n)).map(String::from);
    let after: f64 = arg("after=").map_or(Ok(2.0), |v| v.parse())?;
    let (mut tx, mut rx) = connect(&a[0], &a[1], kind).await?;
    say("in");
    for (w, act) in [("privacy", RemoteAction::PrivacyOn), ("block", RemoteAction::BlockInputOn)] {
        if a.iter().any(|x| x == w) {
            tx.send(&Msg::Action(act)).await?;
        }
    }
    if matches!(kind, SessionKind::Control | SessionKind::View | SessionKind::Camera) {
        tx.send(&Msg::SetQuality { quality: 90, fps: 60 }).await?;
        tx.send(&Msg::AudioOn(true)).await?;
    }
    if let Some(p) = arg("get=") {
        tx.send(&Msg::Download { xfer: 1, path: p }).await?;
    }
    if let Some(d) = arg("put=") {
        tx.send(&Msg::Upload { xfer: 2, dir: d }).await?;
        tx.send(&Msg::FileStart { xfer: 2, path: "hang.bin".into(), size: 1 << 30 }).await?;
        tx.send(&Msg::FileChunk { xfer: 2, data: vec![1; 48 * 1024] }).await?;
    }
    if let Some(t) = arg("open=") {
        let (h, p) = t.rsplit_once(':').unwrap();
        tx.send(&Msg::TunnelOpen { id: 1, host: h.into(), port: p.parse()? }).await?;
    }
    if kind == SessionKind::Terminal {
        tx.send(&Msg::TermSize { cols: 80, rows: 25 }).await?;
    }
    let end = Instant::now() + Duration::from_secs_f64(after);
    let mut typed = false;
    while Instant::now() < end {
        match tokio::time::timeout(Duration::from_millis(50), rx.recv()).await {
            Ok(m) => match m? {
                None => bail!("closed"),
                Some(Msg::Frame { seq, .. } | Msg::Video { seq, .. }) => tx.send(&Msg::FrameAck { seq }).await?,
                Some(Msg::TermData(_)) if !typed => {
                    typed = true;
                    tx.send(&Msg::TermData(b"yes live-check-flood\n".to_vec())).await?;
                }
                Some(Msg::ActionDone { action, error }) => say(&format!("{action:?} {error:?}")),
                Some(Msg::PrivacyState { on, error }) => say(&format!("privacy {on} {error:?}")),
                _ => {}
            },
            Err(_) => {}
        }
    }
    // Asked for more pictures than are taken, so that the host always has something to send.
    for s in 0..40 {
        tx.send(&Msg::FrameAck { seq: s }).await?;
    }
    never_reads(tx, rx, a).await
}

async fn stall(a: &[String]) -> Result<()> {
    let (mut tx, mut rx) = connect(&a[0], &a[1], SessionKind::Control).await?;
    for (w, act) in [("privacy", RemoteAction::PrivacyOn), ("block", RemoteAction::BlockInputOn)] {
        if a.iter().any(|x| x == w) {
            tx.send(&Msg::Action(act)).await?;
        }
    }
    let (h, p) = a[2].rsplit_once(':').unwrap();
    tx.send(&Msg::TunnelOpen { id: 1, host: h.into(), port: p.parse()? }).await?;
    say("in");
    let send = tokio::spawn(async move {
        // More than the far end and every buffer on the way hold.
        let mut n = 0u64;
        loop {
            if let Err(e) = tx.send(&Msg::TunnelData { id: 1, data: vec![7; 32 * 1024] }).await {
                say(&format!("sending ended after {n} pieces: {e:#}"));
                return;
            }
            n += 1;
            if n % 200 == 0 {
                say(&format!("sent {n} pieces"));
            }
        }
    });
    loop {
        match rx.recv().await {
            Ok(Some(Msg::Frame { .. } | Msg::Video { .. } | Msg::Cursor { .. } | Msg::Audio { .. })) => {}
            Ok(Some(Msg::Resolutions { .. })) => {}
            Ok(Some(m)) => say(&format!("{m:?}").chars().take(300).collect::<String>()),
            Ok(None) => {
                say("closed");
                break;
            }
            Err(e) => {
                say(&format!("gone: {e:#}"));
                break;
            }
        }
    }
    send.abort();
    Ok(())
}

#[cfg(target_os = "linux")]
fn paint(a: &[String]) -> Result<()> {
    use x11rb::{
        connection::{Connection, RequestConnection},
        protocol::xproto::*,
        wrapper::ConnectionExt as _,
    };
    let (secs, fps): (f64, f64) = (a[0].parse()?, a[1].parse()?);
    let (c, s) = x11rb::connect(None)?;
    let screen = &c.setup().roots[s];
    let (w, h) = (960u16, 600u16);
    let win = c.generate_id()?;
    c.create_window(24, win, screen.root, 0, 0, w, h, 0, WindowClass::INPUT_OUTPUT, 0, &CreateWindowAux::new().override_redirect(1).event_mask(EventMask::EXPOSURE))?;
    c.map_window(win)?;
    let gc = c.generate_id()?;
    c.create_gc(gc, win, &CreateGCAux::new())?;
    c.sync()?;
    let (wu, hu) = (w as usize, h as usize);
    let end = Instant::now() + Duration::from_secs_f64(secs);
    let mut n = 0usize;
    let mut buf = vec![0u8; wu * hu * 4];
    let step = Duration::from_secs_f64(1.0 / fps);
    let mut next = Instant::now();
    // Rows of a PutImage that fit in one request.
    let rows = ((c.maximum_request_bytes() - 64) / (wu * 4)).min(hu);
    while Instant::now() < end {
        n += 1;
        for y in 0..hu {
            for x in 0..wu {
                let o = (y * wu + x) * 4;
                let v = ((x + n * 7) ^ (y + n * 3)) as u32;
                buf[o] = (v & 255) as u8;
                buf[o + 1] = ((x * 2 + n * 11) & 255) as u8;
                buf[o + 2] = ((y * 3 + n * 5) & 255) as u8;
            }
        }
        let t = now_ms() & 0xffff;
        for b in 0..BITS {
            let on = t >> (BITS - 1 - b) & 1 == 1;
            for y in 0..SIDE {
                let o = (y * wu + b * SIDE) * 4;
                buf[o..o + SIDE * 4].fill(if on { 255 } else { 0 });
            }
        }
        let mut y = 0;
        while y < hu {
            let k = rows.min(hu - y);
            c.put_image(ImageFormat::Z_PIXMAP, win, gc, w, k as u16, 0, y as i16, 0, 24, &buf[y * wu * 4..(y + k) * wu * 4])?;
            y += k;
        }
        c.sync()?;
        next += step;
        if let Some(d) = next.checked_duration_since(Instant::now()) {
            std::thread::sleep(d);
        } else {
            next = Instant::now();
        }
    }
    eprintln!("painted {:.1} a second", n as f64 / secs);
    Ok(())
}

#[cfg(not(target_os = "linux"))]
fn paint(_: &[String]) -> Result<()> {
    bail!("only on X")
}

#[tokio::main]
async fn main() -> Result<()> {
    let a: Vec<String> = std::env::args().skip(1).collect();
    match a.first().map(String::as_str) {
        Some("paint") => paint(&a[1..]),
        Some("watch") => watch(&a[1..]).await,
        Some("hang") => hang(&a[1..]).await,
        Some("stall") => stall(&a[1..]).await,
        _ => bail!("paint, watch, hang or stall"),
    }
}
