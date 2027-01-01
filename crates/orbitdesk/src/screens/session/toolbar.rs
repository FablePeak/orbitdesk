//! The bar over the other computer's screen: displays, picture, keyboard,
//! call, sound, recording, privacy, actions, chat and files. It offers only
//! what the other computer allows and what a custom client doesn't hide.

use nsh_base::theme;
use nsh_core::element::desktop::current_window;
use nsh_core::keyboard::KeyEvent;
use nsh_core::prelude::*;
use nsh_core::desktop::{WindowAttributes, WindowLevel, WindowMode};
use orbitdesk_proto::msg::{Msg, RemoteAction, SessionKind};

use super::{Call, Dialog, Session, State};
use crate::config::{CodecPref, KeyboardMode, Quality, ScrollStyle, ViewStyle};
use crate::screens::store::Store;
use crate::ui::{self, Entry, Icon, Look};

/// What a custom client or strategy hides (`hide-toolbar-*`).
#[derive(Clone, Copy, PartialEq)]
struct Hidden {
    display: bool,
    keyboard: bool,
    call: bool,
    record: bool,
}

/// Which buttons there are.
#[derive(Clone, Copy, PartialEq)]
struct Shown {
    hidden: Hidden,
    input: bool,
    clipboard: bool,
    audio: bool,
    recording: bool,
    privacy: bool,
    chat: bool,
    files: bool,
    control: bool,
}

/// The words of a quality preset.
pub fn quality_words(q: Quality) -> String {
    match q {
        Quality::Best => t!("quality.good"),
        Quality::Balanced => t!("quality.balanced"),
        Quality::Fast => t!("quality.speed"),
    }
    .to_string()
}

fn codec_words(c: CodecPref) -> String {
    match c {
        CodecPref::Auto => t!("codec.auto").to_string(),
        CodecPref::H264 => "H.264".into(),
        CodecPref::Jpeg => t!("codec.jpeg").to_string(),
    }
}

/// A button of the bar: an icon, with its words on hover and for screen
/// readers. The keyboard goes back to the session once it has done its thing.
fn tool(
    session: Session,
    which: Icon,
    look: Look,
    words: impl Fn() -> String + Clone + 'static,
    press: impl Fn() + 'static,
) -> impl IntoElement {
    let said = words.clone();
    let press = move || {
        press();
        session.keys_back();
    };
    ui::tip(ui::icon_button(look, which, move || words(), press), move || said().into())
}

/// A button of the bar that opens a menu.
fn tool_menu(
    session: Session,
    which: Icon,
    words: impl Fn() -> String + Clone + 'static,
    entries: impl Fn() -> Vec<Entry> + 'static,
) -> impl IntoElement {
    let said = words.clone();
    let trigger = ui::tip(ui::icon_button(Look::Quiet, which, move || words(), || {}), move || said().into());
    ui::menu_then(trigger, entries, move || session.keys_back())
}

/// The bar, hanging from the top of the screen while `open`.
pub fn toolbar(store: Store, session: Session, open: Signal<bool>, on_top: Signal<bool>) -> View {
    view()
        .absolute()
        .top(px(8.0))
        .left(px(0.0))
        .right(px(0.0))
        .items_center()
        .gap(px(4.0))
        .pointer_events(PointerEvents::BoxNone)
        // A press on the bar, or between its buttons, leaves the keyboard be.
        .focusable(false)
        // Who walked here with Tab gives the keyboard back with Escape.
        .on_key_down(move |e: &KeyEvent| {
            if e.key == "Escape" {
                session.keys_back();
            }
        })
        .child(when(move || open.get(), move || bar(store, session, on_top)))
        .child(
            dynamic(move || {
                let shown = open.get();
                ui::icon_button(
                    Look::Soft,
                    if shown { Icon::Fold } else { Icon::Down },
                    move || if shown { t!("toolbar.hide") } else { t!("toolbar.show") },
                    move || {
                        open.set(!shown);
                        session.keys_back();
                    },
                )
                .h(px(22.0))
                .w(px(56.0))
                .rounded_full()
            }),
        )
}

/// A button of the bar whose state changes while the keyboard may be on it: it
/// stays the same button, lit as `lit` while `on`.
fn toggle_tool(
    session: Session,
    which: impl Fn() -> Icon + 'static,
    lit: Look,
    words: impl Fn() -> String + Clone + 'static,
    on: impl Fn() -> bool + Copy + 'static,
    press: impl Fn() + 'static,
) -> impl IntoElement {
    let said = words.clone();
    let press = move || {
        press();
        session.keys_back();
    };
    ui::tip(ui::lit_button(lit, which, words, on, press), move || said().into())
}

fn bar(store: Store, session: Session, on_top: Signal<bool>) -> View {
    let state = session.state;
    let shown = computed(move || {
        let hidden = store.cfg.with(|c| Hidden {
            display: c.flag("hide-toolbar-display-settings"),
            keyboard: c.flag("hide-toolbar-keyboard-settings"),
            call: c.flag("hide-toolbar-voice-call"),
            record: c.flag("hide-recording-button"),
        });
        state.with(|s| Shown {
            hidden,
            input: s.perms.input,
            clipboard: s.perms.clipboard,
            audio: s.perms.audio,
            recording: s.perms.recording,
            privacy: s.perms.privacy,
            chat: s.perms.chat(),
            files: s.perms.file_transfer,
            control: s.kind == SessionKind::Control,
        })
    });
    let call = computed(move || state.with(|s| s.call != Call::None));
    let sound = computed(move || state.with(|s| s.sound));
    let recording = computed(move || state.with(|s| s.recording.is_some()));
    let private = computed(move || state.with(|s| s.privacy));
    let unread = computed(move || state.with(|s| s.unread));
    let display = computed(move || state.with(|s| s.display));
    let pinned = computed(move || !store.cfg.with(|c| c.toolbar_unpinned));

    view()
        .flex_row()
        .flex_wrap()
        .justify_center()
        .items_center()
        .gap(px(2.0))
        .px(px(8.0))
        .py(px(6.0))
        .max_w(relative(0.96))
        .rounded(px(ui::radius::PANEL))
        .bg(move || theme().card)
        .text_color(move || theme().card_foreground)
        .shadow(ui::drop_shadow())
        .test_id("session-toolbar")
        .child(
            view()
                .relative()
                .child(tool_menu(session, Icon::Screens, || t!("toolbar.displays").to_string(), move || display_menu(session)))
                .child(
                    view()
                        .absolute()
                        .top(px(0.0))
                        .right(px(0.0))
                        .min_w(px(16.0))
                        .h(px(16.0))
                        .items_center()
                        .justify_center()
                        .rounded_full()
                        .pointer_events(PointerEvents::None)
                        .bg(move || theme().primary)
                        .child(text(move || format!("{}", display.get() + 1)).text_size(px(11.0)).text_color(move || theme().primary_foreground)),
                ),
        )
        .child(when(
            move || !shown.get().hidden.display,
            move || tool_menu(session, Icon::Window, || t!("toolbar.picture").to_string(), move || picture_menu(store, session, on_top)),
        ))
        .child(when(
            move || {
                let s = shown.get();
                s.control && (s.input || s.clipboard) && !s.hidden.keyboard
            },
            move || tool_menu(session, Icon::Keys, || t!("toolbar.keyboard").to_string(), move || keyboard_menu(store, session)),
        ))
        .child(when(
            move || {
                let s = shown.get();
                s.control && s.audio && !s.hidden.call
            },
            move || {
                toggle_tool(
                    session,
                    || Icon::Mic,
                    Look::Danger,
                    move || if call.get() { t!("toolbar.endCall") } else { t!("toolbar.call") }.to_string(),
                    move || call.get(),
                    move || session.voice_call(),
                )
            },
        ))
        .child(when(
            move || shown.get().audio,
            move || {
                toggle_tool(
                    session,
                    move || if sound.get() { Icon::Sound } else { Icon::Mute },
                    Look::Quiet,
                    move || if sound.get() { t!("toolbar.muteSound") } else { t!("toolbar.playSound") }.to_string(),
                    move || false,
                    move || session.sound(),
                )
            },
        ))
        .child(when(
            move || {
                let s = shown.get();
                s.recording && !s.hidden.record
            },
            move || {
                toggle_tool(
                    session,
                    || Icon::Record,
                    Look::Danger,
                    move || if recording.get() { t!("toolbar.stopRecording") } else { t!("toolbar.record") }.to_string(),
                    move || recording.get(),
                    move || session.record(),
                )
            },
        ))
        .child(when(
            move || {
                let s = shown.get();
                s.privacy && s.control
            },
            move || {
                toggle_tool(
                    session,
                    || Icon::ScreenOff,
                    Look::Soft,
                    move || if private.get() { t!("toolbar.privacyOff") } else { t!("toolbar.privacyOn") }.to_string(),
                    move || private.get(),
                    move || {
                        let action = if private.get_untracked() { RemoteAction::PrivacyOff } else { RemoteAction::PrivacyOn };
                        session.send(Msg::Action(action))
                    },
                )
            },
        ))
        .child(when(
            move || shown.get().control,
            move || tool_menu(session, Icon::Zap, || t!("toolbar.actions").to_string(), move || action_menu(store, session)),
        ))
        .child(when(
            move || shown.get().chat,
            move || {
                view()
                    .relative()
                    .child(tool(session, Icon::Chat, Look::Quiet, || t!("session.chat").to_string(), move || {
                        session.show_chat(!state.with_untracked(|s| s.chat_open))
                    }))
                    .child(
                        view()
                            .absolute()
                            .top(px(4.0))
                            .right(px(4.0))
                            .size(px(9.0))
                            .rounded_full()
                            .pointer_events(PointerEvents::None)
                            .bg(move || theme().primary)
                            .opacity(move || if unread.get() > 0 { 1.0_f32 } else { 0.0 }),
                    )
            },
        ))
        .child(when(
            move || shown.get().files,
            move || tool(session, Icon::Folder, Look::Quiet, || t!("peer.transferFile").to_string(), move || open_beside(store, session, SessionKind::FileTransfer)),
        ))
        .child(dynamic(move || {
            let on = pinned.get();
            tool(session, Icon::Pin, if on { Look::Soft } else { Look::Quiet }, move || if on { t!("toolbar.unpin") } else { t!("toolbar.pin") }.to_string(), move || {
                store.change(|c| c.toolbar_unpinned = on)
            })
        }))
        .child(tool(session, Icon::X, Look::Danger, || t!("toolbar.disconnect").to_string(), move || session.close(store)))
}

/// Another kind of session with the same computer and password.
fn open_beside(store: Store, session: Session, kind: SessionKind) {
    let (target, password) = session.live.with(|l| (l.target.clone(), l.password.clone()));
    super::open(store, target, password, kind);
}

fn display_menu(session: Session) -> Vec<Entry> {
    let s: State = session.state.get_untracked();
    let current = s.display;
    let mut out: Vec<Entry> = s
        .displays
        .iter()
        .map(|d| {
            let n = d.index;
            let words = t!("toolbar.display", number = n + 1, width = d.width, height = d.height);
            Entry::toggle(words, n == current, move || session.show_display(n))
        })
        .collect();
    // The sizes the shown display can switch to.
    let sizes = s.resolutions.get(&current).filter(|_| s.perms.input && !s.opts.view_only);
    if let Some((now, list)) = sizes {
        let (now, mut list) = (*now, list.clone());
        if list.len() > 12 {
            // Many modes: keep the ones shaped like the screen now.
            let ratio = now.0 as f32 / now.1.max(1) as f32;
            list.retain(|&(w, h)| (w, h) == now || ((w as f32 / h.max(1) as f32) - ratio).abs() < 0.02);
            list.truncate(12);
        }
        if !list.is_empty() {
            out.push(Entry::Separator);
        }
        for (w, h) in list {
            out.push(Entry::toggle(t!("toolbar.resolution", width = w, height = h), (w, h) == now, move || {
                session.send(Msg::SetResolution { display: current, width: w, height: h })
            }));
        }
    }
    out
}

/// Wayland has no way for a window to ask to stay above the others.
fn wayland() -> bool {
    cfg!(target_os = "linux")
        && std::env::var_os("WAYLAND_DISPLAY").is_some()
        && !std::env::var("GDK_BACKEND").is_ok_and(|backend| backend.starts_with("x11"))
}

fn picture_menu(store: Store, session: Session, on_top: Signal<bool>) -> Vec<Entry> {
    let s = session.state.get_untracked();
    let opts = s.opts;
    let option = move |words: String, on: bool, f: fn(&mut crate::config::ViewOpts)| Entry::toggle(words, on, move || session.set_opts(store, f));
    let style = move |words: String, v: ViewStyle| Entry::toggle(words, opts.style == v, move || session.set_opts(store, move |o| o.style = v));
    let mut out = vec![
        style(t!("toolbar.originalSize").into(), ViewStyle::Original),
        style(t!("toolbar.shrink").into(), ViewStyle::Shrink),
        style(t!("toolbar.stretch").into(), ViewStyle::Stretch),
    ];
    let percent = (opts.scale_factor() * 100.0).round();
    out.push(Entry::toggle(t!("toolbar.scale", percent = percent), opts.style == ViewStyle::Custom, move || {
        session.state.update(|s| s.dialog = Some(Dialog::Scale(percent as u16)))
    }));
    if matches!(opts.style, ViewStyle::Original | ViewStyle::Custom) {
        out.push(Entry::Separator);
        for (v, words) in [(ScrollStyle::Auto, t!("toolbar.scrollMouse")), (ScrollStyle::Bars, t!("toolbar.scrollBars"))] {
            out.push(Entry::toggle(words, opts.scroll == v, move || session.set_opts(store, move |o| o.scroll = v)));
        }
    }
    out.push(Entry::Separator);
    for q in Quality::ALL {
        out.push(Entry::toggle(quality_words(q), s.quality == q && s.custom_quality.is_none(), move || {
            session.state.update(|s| {
                s.quality = q;
                s.custom_quality = None;
            });
            let (quality, fps) = q.preset();
            session.send(Msg::SetQuality { quality, fps });
        }));
    }
    let now = s.custom_quality.unwrap_or_else(|| s.quality.preset());
    out.push(Entry::toggle(t!("toolbar.custom"), s.custom_quality.is_some(), move || {
        session.state.update(|s| s.dialog = Some(Dialog::Quality(now.0, now.1)))
    }));
    if s.kind == SessionKind::Control {
        out.push(Entry::Separator);
        for c in CodecPref::ALL {
            out.push(Entry::toggle(t!("toolbar.codec", name = codec_words(c)), s.codec == c, move || {
                session.state.update(|s| s.codec = c);
                session.send(Msg::SetCodec(c.codec()));
            }));
        }
    }
    out.push(Entry::Separator);
    out.push(option(t!("toolbar.showCursor").into(), opts.show_remote_cursor, |o| o.show_remote_cursor ^= true));
    if opts.show_remote_cursor {
        out.push(option(t!("toolbar.zoomCursor").into(), opts.zoom_cursor, |o| o.zoom_cursor ^= true));
    }
    if s.kind == SessionKind::Control {
        out.push(option(t!("toolbar.followCursor").into(), opts.follow_cursor, |o| o.follow_cursor ^= true));
        if s.displays.len() > 1 {
            out.push(option(t!("toolbar.followFocus").into(), opts.follow_window, |o| o.follow_window ^= true));
        }
    }
    out.push(option(t!("toolbar.qualityMonitor").into(), opts.quality_monitor, |o| o.quality_monitor ^= true));
    out.push(Entry::Separator);
    out.push(Entry::plain(t!("toolbar.refresh"), move || session.send(Msg::Refresh)));
    // With nothing left behind there is no point in moving.
    if !store.sessions.is_apart(session.id) && store.sessions.here().len() > 1 {
        out.push(Entry::plain(t!("toolbar.newWindow"), move || session.move_out(store)));
    }
    // Read here, while the menu is being built inside its window.
    let window = current_window();
    let full = window.state().is_some_and(|w| w.mode == WindowMode::FullScreen);
    let level = {
        let window = window.clone();
        move || {
            if wayland() {
                return session.notice(store, t!("session.ontopFailed", reason = t!("ontop.wayland")));
            }
            let on = !on_top.get_untracked();
            on_top.set(on);
            let mut attributes = WindowAttributes::default();
            attributes.level = Some(if on { WindowLevel::Floating } else { WindowLevel::Normal });
            window.set(attributes);
        }
    };
    out.push(Entry::toggle(t!("toolbar.keepOnTop"), on_top.get_untracked(), level));
    // A window of its own has only the screen in it already.
    let main = !store.sessions.is_apart(session.id);
    out.push(Entry::toggle(t!("toolbar.fullScreen"), full, move || {
        window.set_mode(if full { WindowMode::Normal } else { WindowMode::FullScreen });
        if main {
            store.full_screen.set(!full);
        }
    }));
    out
}

fn keyboard_menu(store: Store, session: Session) -> Vec<Entry> {
    let s = session.state.get_untracked();
    let opts = s.opts;
    let option = move |words: String, on: bool, f: fn(&mut crate::config::ViewOpts)| Entry::toggle(words, on, move || session.set_opts(store, f));
    let mut out = Vec::new();
    if s.perms.input {
        for (v, words) in [(KeyboardMode::Map, t!("toolbar.mapMode")), (KeyboardMode::Translate, t!("toolbar.translateMode"))] {
            out.push(Entry::toggle(words, opts.keyboard == v, move || session.set_opts(store, move |o| o.keyboard = v)));
        }
        out.push(Entry::Separator);
        out.push(option(t!("peer.viewOnly").into(), opts.view_only, |o| o.view_only ^= true));
        out.push(option(t!("toolbar.swapButtons").into(), opts.swap_buttons, |o| o.swap_buttons ^= true));
        out.push(option(t!("toolbar.reverseWheel").into(), opts.reverse_wheel, |o| o.reverse_wheel ^= true));
        out.push(option(t!("toolbar.lockAtEnd").into(), opts.lock_after, |o| o.lock_after ^= true));
    }
    if s.perms.clipboard {
        out.push(option(t!("toolbar.clipboardOff").into(), opts.no_clipboard, |o| o.no_clipboard ^= true));
    }
    out
}

/// Other kinds of session, keys, passwords, restart and switching sides.
fn action_menu(store: Store, session: Session) -> Vec<Entry> {
    let s = session.state.get_untracked();
    let cfg = store.core().cfg();
    let act = move |which: Icon, words: String, action: RemoteAction| Entry::new(which, words, move || session.send(Msg::Action(action)));
    let ask = move |which: Icon, words: String, dialog: Dialog| Entry::new(which, words, move || session.state.update(|s| s.dialog = Some(dialog)));
    let mut groups: Vec<Vec<Entry>> = Vec::new();

    let mut group = Vec::new();
    if s.perms.file_transfer {
        group.push(Entry::new(Icon::Folder, t!("peer.transferFile"), move || open_beside(store, session, SessionKind::FileTransfer)));
    }
    if s.perms.tunnel && !cfg.flag("hide-toolbar-tcp-tunneling") {
        group.push(Entry::new(Icon::Tunnel, t!("peer.tunneling"), move || open_beside(store, session, SessionKind::Tunnel)));
    }
    if s.server_session.is_some() && s.connected {
        group.push(ask(Icon::Pencil, t!("toolbar.note").into(), Dialog::Note { then_close: false }));
    }
    groups.push(group);

    let mut group = Vec::new();
    if s.perms.input {
        group.push(act(Icon::Keys, t!("toolbar.ctrlAltDel").into(), RemoteAction::CtrlAltDel));
        group.push(act(Icon::Lock, t!("toolbar.lock").into(), RemoteAction::LockScreen));
        if !cfg.flag("hide-toolbar-os-password") {
            group.push(ask(Icon::Shield, t!("toolbar.osPassword").into(), Dialog::OsPassword));
        }
        if !cfg.flag("hide-toolbar-send-clipboard-keystrokes") {
            group.push(Entry::new(Icon::Copy, t!("toolbar.typeClipboard"), move || session.type_clipboard(store)));
        }
        if s.info.as_ref().is_some_and(|i| i.os == "windows") {
            group.push(act(Icon::Up, t!("toolbar.elevate").into(), RemoteAction::Elevate));
        }
        if s.perms.block_input {
            group.push(if s.blocked {
                act(Icon::Keys, t!("toolbar.unblockInput").into(), RemoteAction::BlockInputOff)
            } else {
                act(Icon::Keys, t!("toolbar.blockInput").into(), RemoteAction::BlockInputOn)
            });
        }
    } else {
        group.push(act(Icon::Lock, t!("toolbar.lock").into(), RemoteAction::LockScreen));
    }
    if s.size.0 > 0 && !cfg.flag("hide-toolbar-screenshot") {
        group.push(Entry::new(Icon::Shot, t!("toolbar.screenshot"), move || session.screenshot(store)));
    }
    groups.push(group);

    if s.perms.actions {
        groups.push(vec![ask(Icon::Spin, t!("toolbar.restart").into(), Dialog::Restart).destructive()]);
    }
    // Only when this app shares this screen and knows the other computer's ID
    // to let in.
    if s.perms.input && store.core().host_mode && s.info.is_some() && s.switching.is_none() && !cfg.flag("hide-toolbar-switch-sides") {
        groups.push(vec![Entry::new(Icon::Screens, t!("toolbar.switchSides"), move || session.switch_sides(store))]);
    }

    let mut out = Vec::new();
    for group in groups.into_iter().filter(|g| !g.is_empty()) {
        if !out.is_empty() {
            out.push(Entry::Separator);
        }
        out.extend(group);
    }
    out
}
