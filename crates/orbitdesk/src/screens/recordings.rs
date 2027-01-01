//! Recordings made here: the folder's list, the chosen one playing, and its
//! export to a video.

use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use nsh_base::{SliderValue, theme};
use nsh_core::prelude::*;
use nsh_gpu::GpuViewExt;

use super::session::picture::{Picture, Placement, Renderer};
use super::session::{size_words, soft};
use super::store::{Place, Store, store};
use crate::controller::Patch;
use crate::graphics::Graphics;
use crate::recording::{self, Player};
use crate::ui::{self, Icon, Look, radius};

/// One recording in the folder.
#[derive(Clone, Debug, PartialEq)]
struct Row {
    path: PathBuf,
    name: String,
    size: u64,
    /// How long it runs, or why it can't be read.
    length: Result<u32, String>,
}

fn list_folder() -> Vec<Row> {
    recording::list(&recording::dir())
        .into_iter()
        .map(|item| {
            let length = recording::Recording::open(&item.path).map(|r| r.duration_ms()).map_err(|e| format!("{e:#}"));
            Row { path: item.path, name: item.name, size: item.size, length }
        })
        .collect()
}

/// A recording being watched.
struct Deck {
    player: Player,
    /// Playing since then, from this position.
    since: Option<(Instant, u32)>,
}

impl Deck {
    fn open(path: &std::path::Path) -> anyhow::Result<Deck> {
        Ok(Deck { player: Player::open(path)?, since: None })
    }

    fn position(&self, now: Instant) -> u32 {
        match self.since {
            Some((at, base)) => (base + now.duration_since(at).as_millis() as u32).min(self.player.duration_ms()),
            None => self.player.pos,
        }
    }

    fn playing(&self) -> bool {
        self.since.is_some()
    }

    /// Plays or pauses; playing from the end starts over.
    fn toggle(&mut self, now: Instant) -> anyhow::Result<()> {
        if self.since.is_some() {
            self.player.pos = self.position(now);
            self.since = None;
        } else {
            if self.player.pos >= self.player.duration_ms() {
                self.player.seek(0)?;
            }
            self.since = Some((now, self.player.pos));
        }
        Ok(())
    }

    fn seek(&mut self, ms: u32, now: Instant) -> anyhow::Result<()> {
        self.player.seek(ms)?;
        if self.since.is_some() {
            self.since = Some((now, self.player.pos));
        }
        Ok(())
    }

    /// Moves the picture on to now, and stops at the end. Whether the picture
    /// changed.
    fn tick(&mut self, now: Instant) -> anyhow::Result<bool> {
        if self.since.is_none() {
            return Ok(false);
        }
        let at = self.position(now);
        let changed = self.player.advance(at)?;
        if at >= self.player.duration_ms() {
            self.since = None;
        }
        Ok(changed)
    }
}

/// What the player's side shows.
#[derive(Clone, Debug, Default, PartialEq)]
struct Shown {
    path: Option<PathBuf>,
    name: String,
    peer: String,
    incoming: bool,
    frame: (u32, u32),
    total: u32,
    position: u32,
    playing: bool,
    error: Option<String>,
}

#[derive(Clone, Copy)]
struct Page {
    store: Store,
    rows: Signal<Arc<Vec<Row>>>,
    shown: Signal<Shown>,
    deck: Stored<Option<Deck>>,
    picture: Stored<Arc<Picture>>,
    /// Counts the plays, so an earlier play's clock stops.
    play: Stored<u32>,
    owner: Owner,
}

impl Page {
    fn select(self, path: PathBuf) {
        let name = self.rows.with_untracked(|rows| rows.iter().find(|r| r.path == path).map(|r| r.name.clone()));
        let mut shown = Shown { path: Some(path.clone()), name: name.unwrap_or_default(), ..Shown::default() };
        let deck = match Deck::open(&path) {
            Ok(deck) => {
                let header = &deck.player.rec.header;
                (shown.peer, shown.incoming) = (header.peer.clone(), header.incoming);
                shown.total = deck.player.duration_ms();
                Some(deck)
            }
            Err(e) => {
                shown.error = Some(format!("{e:#}"));
                self.picture.get().clear();
                None
            }
        };
        self.deck.replace(deck);
        self.shown.set(shown);
        self.show(true);
    }

    /// Brings what is shown up to date with the deck, repainting on a new
    /// picture.
    fn show(self, repaint: bool) {
        let now = Instant::now();
        let picture = self.picture.get();
        let mut shown = self.shown.get_untracked();
        self.deck.with(|deck| {
            let Some(deck) = deck else { return };
            shown.position = deck.position(now);
            shown.playing = deck.playing();
            let image = &deck.player.picture;
            shown.frame = image.dimensions();
            if repaint {
                let (w, h) = (image.width() as usize, image.height() as usize);
                picture.paint((w, h), &[Patch { x: 0, y: 0, w, h, rgba: image.as_raw().clone() }]);
            }
        });
        self.shown.set(shown);
    }

    fn act(self, f: impl FnOnce(&mut Deck) -> anyhow::Result<()>) {
        let failed = self.deck.with(|deck| deck.as_mut().and_then(|d| f(d).err()));
        if let Some(e) = failed {
            self.shown.update(|s| s.error = Some(format!("{e:#}")));
        }
        self.show(true);
    }

    fn toggle(self) {
        self.act(|d| d.toggle(Instant::now()));
        if !self.shown.with_untracked(|s| s.playing) {
            return;
        }
        let play = self.play.with(|n| {
            *n += 1;
            *n
        });
        // About 30 pictures a second, while this page is up.
        self.owner.run(move || {
            spawn(async move {
                loop {
                    timer(Duration::from_millis(33)).await;
                    if self.play.get() != play {
                        break;
                    }
                    let changed = self.deck.with(|deck| deck.as_mut().map(|d| d.tick(Instant::now())));
                    match changed {
                        Some(Ok(changed)) => self.show(changed),
                        Some(Err(e)) => self.act(|_| Err(e)),
                        None => break,
                    }
                    if !self.shown.with_untracked(|s| s.playing) {
                        break;
                    }
                }
            });
        });
    }

    fn reload(self) {
        let rows = list_folder();
        let chosen = self.shown.with_untracked(|s| s.path.clone());
        let gone = chosen.is_some_and(|path| !rows.iter().any(|r| r.path == path));
        self.rows.set(Arc::new(rows));
        if gone {
            self.deck.replace(None);
            self.picture.get().clear();
            self.shown.set(Shown::default());
        }
    }

    /// The selected row moves by one, or to an end.
    fn step(self, key: &str) {
        let rows = self.rows.get_untracked();
        let at = self.shown.with_untracked(|s| rows.iter().position(|r| Some(&r.path) == s.path.as_ref()));
        let to = match key {
            "ArrowDown" => at.map_or(0, |i| i + 1),
            "ArrowUp" => at.map_or(0, |i| i.saturating_sub(1)),
            "Home" => 0,
            "End" => rows.len().saturating_sub(1),
            _ => return,
        };
        if let Some(row) = rows.get(to).filter(|_| Some(to) != at) {
            self.select(row.path.clone());
        }
    }

    /// Writes the chosen one as an AVI beside it, on a thread of its own.
    fn export(self) {
        let store = self.store;
        if store.exporting.get_untracked().is_some() {
            return;
        }
        let Some(source) = self.shown.with_untracked(|s| s.path.clone()) else { return };
        let out = source.with_extension("avi");
        let done = Arc::new(Mutex::new(None::<Result<(), String>>));
        let progress = Arc::new(AtomicU32::new(0));
        let (finished, reached, to) = (done.clone(), progress.clone(), out.clone());
        std::thread::spawn(move || {
            let written = recording::export_avi(&source, &to, 10, |part| {
                reached.store((part * 100.0) as u32, Ordering::Relaxed);
                true
            });
            *finished.lock().unwrap() = Some(written.map(|_| ()).map_err(|e| format!("{e:#}")));
        });
        store.exporting.set(Some(0));
        // It goes on, and says how it went, after this page is left.
        Owner::detached().run(move || {
            spawn(async move {
                loop {
                    timer(Duration::from_millis(200)).await;
                    let Some(result) = done.lock().unwrap().take() else {
                        store.exporting.set(Some(progress.load(Ordering::Relaxed)));
                        continue;
                    };
                    store.exporting.set(None);
                    let file = out.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                    store.toasts.say(match result {
                        Ok(()) => t!("recordings.saved", path = file),
                        Err(e) => t!("recordings.failed", error = e),
                    });
                    break;
                }
            });
        });
    }
}

pub fn recordings() -> View {
    let page = Page {
        store: store(),
        rows: signal(Arc::new(list_folder())),
        shown: signal(Shown::default()),
        deck: stored(None),
        picture: stored(Arc::default()),
        play: stored(0),
        owner: Owner::current(),
    };
    // The newest is ready to play.
    if let Some(first) = page.rows.with_untracked(|r| r.first().map(|r| r.path.clone())) {
        after_answer(move || page.select(first));
    }
    view()
        .flex_1()
        .min_h(px(0.0))
        .flex_row()
        .gap(px(10.0))
        .p(px(12.0))
        .child(folder(page))
        .child(watch(page))
}

fn folder(page: Page) -> View {
    let rows = page.rows;
    let none = computed(move || rows.with(|r| r.is_empty()));
    let path = recording::dir().display().to_string();
    let holder = element_ref();
    let shown = element_ref();
    let list = list(move || rows.with(|r| r.len()), move |at| row(page, holder, at))
        .keys(move || rows.with(|r| r.iter().map(|r| r.name.clone()).collect::<Vec<_>>()))
        .estimated_item_size(px(52.0))
        .element_ref(&shown)
        .flex_1()
        .min_h(px(0.0));
    // The chosen row stays in sight as the arrows move it.
    effect(move || {
        let chosen = page.shown.with(|s| s.path.clone());
        let at = rows.with_untracked(|r| r.iter().position(|r| Some(&r.path) == chosen.as_ref()));
        if let Some(at) = at {
            shown.scroll_to_index(at as u32, Percentage(0.5), px(0.0), false);
        }
    });
    let tool = |which: Icon, words: fn() -> String, press: Box<dyn Fn()>| {
        ui::tip(ui::icon_button(Look::Quiet, which, words, move || press()), move || words().into())
    };
    ui::panel()
        .flex_none()
        .w(px(300.0))
        .min_h(px(0.0))
        .p_3()
        .gap_2()
        .child(
            view()
                .flex_row()
                .items_center()
                .child(tool(
                    Icon::Left,
                    || t!("files.back").to_string(),
                    Box::new(move || page.store.place.set(Place::Settings)),
                ))
                .child(ui::subtitle(|| t!("settings.general.recordings")).flex_1().min_w(px(0.0)).truncate())
                .child(tool(Icon::Spin, || t!("toolbar.refresh").to_string(), Box::new(move || page.reload())))
                .child(tool(
                    Icon::Folder,
                    || t!("settings.general.openFolder").to_string(),
                    Box::new(move || {
                        if let Err(e) = recording::open_folder(&recording::dir()) {
                            page.store.toasts.say(format!("{e:#}"));
                        }
                    }),
                )),
        )
        .child(when(move || none.get(), || ui::note(|| t!("recordings.empty")).p_2()))
        .child(
            view()
                .flex_1()
                .min_h(px(0.0))
                .rounded(px(radius::INNER))
                .focusable(true)
                .element_ref(&holder)
                .on_key_down(move |e: &KeyEvent| page.step(&e.key))
                .label(|| t!("settings.general.recordings"))
                .test_id("recordings")
                .focus_visible(|s| s.outline(px(2.0)).outline_color(move || theme().ring))
                .child(list),
        )
        .child(ui::note(path).truncate())
}

fn row(page: Page, holder: ElementRef, at: Position) -> impl IntoElement {
    let rows = page.rows;
    let item = move || rows.with(|r| r.get(at.index()).cloned());
    let chosen = move || {
        let path = item().map(|r| r.path);
        page.shown.with(|s| s.path == path)
    };
    let under = move || {
        item().map_or(String::new(), |r| match r.length {
            Ok(ms) => format!("{}  ·  {}", recording::clock(ms), size_words(r.size)),
            Err(e) => e,
        })
    };
    view()
        .on_press(move |_: &PressEvent| {
            holder.focus();
            if let Some(row) = untracked(item) {
                page.select(row.path);
            }
        })
        .cursor_pointer()
        .role(AccessibilityRole::Button)
        .label(move || item().map(|r| r.name).unwrap_or_default())
        .accessibility_state(move || AccessibilityState { selected: chosen(), ..Default::default() })
        .flex_row()
        .items_center()
        .gap_3()
        .h(px(52.0))
        .px(px(10.0))
        .rounded(px(radius::INNER))
        .bg(move || if chosen() { theme().accent } else { theme().card })
        .hover(|s| s.bg(move || theme().accent))
        .child(ui::icon::sized(Icon::Record, 18.0, 1.8).text_color(move || theme().muted_foreground))
        .child(
            view()
                .flex_1()
                .min_w(px(0.0))
                .child(text(move || item().map(|r| r.name).unwrap_or_default()).truncate().text_size(px(13.5)))
                .child(ui::note(under).truncate()),
        )
}

fn watch(page: Page) -> View {
    let shown = page.shown;
    let open = computed(move || shown.with(|s| s.path.is_some() && s.total_known()));
    let error = computed(move || shown.with(|s| s.error.clone()));
    ui::panel()
        .flex_1()
        .min_w(px(0.0))
        .min_h(px(0.0))
        .p_3()
        .gap_3()
        .child(when(
            move || !open.get(),
            move || {
                view().flex_1().items_center().justify_center().child(ui::note(move || {
                    error.get().unwrap_or_else(|| t!("recordings.pick").to_string())
                }))
            },
        ))
        .child(when(move || open.get(), move || player(page)))
}

impl Shown {
    /// A recording is open: it has a picture to show.
    fn total_known(&self) -> bool {
        self.frame.0 > 0
    }
}

fn player(page: Page) -> View {
    let shown = page.shown;
    let exporting = page.store.exporting;
    let title = move || shown.with(|s| s.name.clone());
    let who = move || {
        shown.with(|s| {
            if s.incoming {
                t!("recordings.recordedHere", who = s.peer)
            } else {
                t!("recordings.with", who = s.peer)
            }
            .to_string()
        })
    };
    let export_words = move || match exporting.get() {
        Some(percent) => t!("recordings.exporting", percent = percent),
        None => t!("recordings.export"),
    };
    let playing = computed(move || shown.with(|s| s.playing));
    let play_words = move || if playing.get() { t!("recordings.pause") } else { t!("recordings.play") }.to_string();
    let picture = move || if playing.get() { Icon::Pause } else { Icon::Play };
    let play = ui::swap_button(Look::Soft, picture, play_words, move || page.toggle()).test_id("play");
    // Where the slider is held. The picture is decoded once it is let go:
    // doing it at every step would freeze the window.
    let aim = signal(None::<u32>);
    let at = move || aim.get().unwrap_or_else(|| shown.with(|s| s.position));
    let times = move || format!("{} / {}", recording::clock(at()), shown.with(|s| recording::clock(s.total)));
    view()
        .flex_1()
        .min_h(px(0.0))
        .gap_3()
        .child(
            view()
                .flex_row()
                .items_center()
                .gap_3()
                .child(
                    view()
                        .flex_1()
                        .min_w(px(0.0))
                        .child(ui::subtitle(title).truncate())
                        .child(ui::note(who).truncate()),
                )
                .child(
                    ui::button(Look::Soft, export_words, move || page.export())
                        .disabled(move || exporting.get().is_some())
                        .test_id("export"),
                ),
        )
        .child(screen(page))
        .child(
            view()
                .flex_row()
                .items_center()
                .gap_3()
                .child(ui::tip(play, move || play_words().into()))
                .child(ui::note(times).flex_none().w(px(100.0)).tabular_nums())
                .child(
                    ui::slider(
                        || t!("recordings.position").into(),
                        move || f64::from(at()),
                        move || shown.with(|s| s.total.max(1) as f64),
                        1000.0,
                        move |ms| aim.set(Some(ms as u32)),
                    )
                    .on_change_end(move |v: &SliderValue| {
                        page.act(|d| d.seek(v.start() as u32, Instant::now()));
                        aim.set(None);
                    })
                    .flex_1()
                    .test_id("seek"),
                ),
        )
        .child(when(
            move || shown.with(|s| s.error.is_some()),
            move || {
                text(move || shown.with(|s| s.error.clone().unwrap_or_default()))
                    .text_size(px(13.0))
                    .text_color(move || theme().destructive)
            },
        ))
}

/// The picture, as large as fits.
fn screen(page: Page) -> View {
    let picture = page.picture.get();
    let place: Placement = Placement::default();
    let area = signal((0.0_f32, 0.0_f32));
    let frame = computed(move || page.shown.with(|s| s.frame));
    let told = (picture.clone(), place.clone());
    effect(move || {
        let ((aw, ah), (w, h)) = (area.get(), frame.get());
        if aw > 0.0 && ah > 0.0 && w > 0 && h > 0 {
            *told.1.lock().unwrap() = contain((aw, ah), (w as f32, h as f32));
            told.0.wake();
        }
    });
    let store = use_context::<Store>();
    let soft = computed(move || store.is_some_and(|s| s.graphics.get() == Graphics::Nothing));
    view()
        .flex_1()
        .min_h(px(0.0))
        .relative()
        .rounded(px(radius::INNER))
        .overflow_hidden()
        .bg(crate::ui::theme::terminal_background)
        .on_layout(move |b: &Bounds<Points>| area.set((b.size.width.0, b.size.height.0)))
        .child(dynamic(move || {
            let (picture, place) = (picture.clone(), place.clone());
            match (soft.get(), store) {
                (true, Some(store)) => soft::screen(
                    picture,
                    untracked(|| store.core()),
                    move || {
                        let ((aw, ah), (w, h)) = (area.get_untracked(), frame.get_untracked());
                        if w == 0 || h == 0 {
                            return [0.0; 4];
                        }
                        let [x, y, pw, ph] = contain((aw, ah), (w as f32, h as f32));
                        [x * aw, y * ah, pw * aw, ph * ah]
                    },
                    move || area.get_untracked(),
                    || {},
                )
                .into_element(),
                _ => gpu_view()
                    .renderer(move || Renderer::new(Arc::clone(&picture), Arc::clone(&place)))
                    .absolute()
                    .inset_0()
                    .pointer_events(PointerEvents::None)
                    .into_element(),
            }
        }))
}

/// Where a `picture` sits in an `area`, as fractions of it, as large as fits
/// and in the middle.
fn contain(area: (f32, f32), picture: (f32, f32)) -> [f32; 4] {
    let scale = (area.0 / picture.0).min(area.1 / picture.1);
    let (w, h) = (picture.0 * scale / area.0, picture.1 * scale / area.1);
    [(1.0 - w) / 2.0, (1.0 - h) / 2.0, w, h]
}

#[cfg(test)]
mod tests {
    use orbitdesk_proto::msg::Tile;

    use super::*;

    #[test]
    fn a_picture_is_fitted_in_the_middle() {
        assert_eq!(contain((200.0, 100.0), (100.0, 100.0)), [0.25, 0.0, 0.5, 1.0]);
        assert_eq!(contain((100.0, 200.0), (100.0, 100.0)), [0.0, 0.25, 1.0, 0.5]);
    }

    /// A tenth of a second of a small black screen.
    fn recorded(dir: &std::path::Path) -> PathBuf {
        let black = image::RgbImage::new(16, 16);
        let mut jpeg = Vec::new();
        black.write_to(&mut std::io::Cursor::new(&mut jpeg), image::ImageFormat::Jpeg).unwrap();
        let tile = Tile { x: 0, y: 0, w: 16, h: 16, jpeg };
        let mut recorder = recording::Recorder::create(dir, "a", false).unwrap();
        recorder.frame(16, 16, true, std::slice::from_ref(&tile));
        std::thread::sleep(Duration::from_millis(100));
        recorder.frame(16, 16, true, std::slice::from_ref(&tile));
        recorder.finish().0
    }

    #[test]
    fn the_deck_plays_pauses_seeks_and_starts_over() {
        let dir = std::env::temp_dir().join(format!("orbitdesk-deck-{}", std::process::id()));
        let mut deck = Deck::open(&recorded(&dir)).unwrap();
        let total = deck.player.duration_ms();
        assert!(total >= 100);
        let start = Instant::now();
        deck.toggle(start).unwrap();
        assert!(deck.playing());
        assert_eq!(deck.position(start + Duration::from_millis(40)), 40);
        deck.toggle(start + Duration::from_millis(40)).unwrap();
        assert_eq!((deck.playing(), deck.position(start)), (false, 40));
        // Past the end it stops there.
        deck.toggle(start).unwrap();
        deck.tick(start + Duration::from_secs(5)).unwrap();
        assert_eq!((deck.playing(), deck.position(start)), (false, total));
        // Playing again starts from the beginning.
        deck.toggle(start).unwrap();
        assert_eq!(deck.position(start), 0);
        deck.seek(50, start).unwrap();
        assert_eq!(deck.position(start), 50);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
