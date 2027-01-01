//! File transfer: this computer on the left, the other one on the right, and
//! the list of transfers. The lists are plain state that says what to send;
//! the views are at the end.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use nsh_base::theme;
use nsh_core::element::{PressEvent, TransformOrigin};
use nsh_core::keyboard::KeyEvent;
use nsh_core::prelude::*;
use nsh_core::geometry::Percentage;
use orbitdesk_proto::msg::{FileEntry, Msg};

use super::{Session, engine_words};
use crate::controller::FileCmd;
use crate::screens::store::Store;
use crate::ui::{self, Eased, Icon, Look, motion, radius, theme as tokens};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Side {
    Local,
    Remote,
}

impl Side {
    fn test_id(self) -> &'static str {
        match self {
            Side::Local => "local",
            Side::Remote => "remote",
        }
    }
}

/// One computer's folder as shown.
#[derive(Clone, PartialEq, Default)]
pub struct Pane {
    pub path: String,
    pub entries: Arc<Vec<FileEntry>>,
    pub selected: Option<usize>,
    pub error: Option<String>,
    pub roots: Vec<String>,
    /// Folders to go back to.
    back: Vec<String>,
    /// A new folder's name is being typed.
    pub naming: bool,
    /// Asked to delete the selected entry, waiting for a yes.
    pub confirm: bool,
}

#[derive(Clone, PartialEq, Debug)]
pub struct Transfer {
    pub xfer: u32,
    /// From here to there.
    pub up: bool,
    pub name: String,
    /// The file being sent now.
    pub file: String,
    pub bytes: u64,
    /// The whole size, known for a single file.
    pub total: Option<u64>,
    pub done: bool,
    pub error: Option<String>,
}

#[derive(Clone, PartialEq, Default)]
pub struct Files {
    pub local: Pane,
    pub remote: Pane,
    /// The path separator of the other computer.
    windows: bool,
    pub transfers: Vec<Transfer>,
    next_xfer: u32,
    next_req: u32,
    /// The listing being waited for.
    list_req: u32,
}

/// Hidden files stay hidden, as most file managers have them; folders first.
fn visible(mut entries: Vec<FileEntry>) -> Arc<Vec<FileEntry>> {
    entries.retain(|e| !e.name.starts_with('.'));
    entries.sort_by(|a, b| b.is_dir.cmp(&a.is_dir).then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase())));
    Arc::new(entries)
}

impl Files {
    /// With this computer's home folder listed.
    pub fn new() -> Self {
        let mut files = Files::default();
        files.local.roots = crate::files::roots();
        let home = files.local.roots.first().cloned().unwrap_or_else(|| "/".into());
        files.list_local(&home);
        files
    }

    pub fn pane(&self, side: Side) -> &Pane {
        match side {
            Side::Local => &self.local,
            Side::Remote => &self.remote,
        }
    }

    fn pane_mut(&mut self, side: Side) -> &mut Pane {
        match side {
            Side::Local => &mut self.local,
            Side::Remote => &mut self.remote,
        }
    }

    fn list_local(&mut self, path: &str) {
        match crate::files::list(path) {
            Ok((path, entries)) => {
                self.local.path = path;
                self.local.entries = visible(entries);
                self.local.selected = None;
                self.local.error = None;
            }
            Err(e) => self.local.error = Some(format!("{path}: {e}")),
        }
    }

    fn req(&mut self) -> u32 {
        self.next_req += 1;
        self.next_req
    }

    fn list_remote(&mut self, path: String) -> Msg {
        let req = self.req();
        self.list_req = req;
        Msg::ListDir { req, path }
    }

    /// Connected: asks the other computer where to start.
    pub fn connected(&mut self, windows: bool) -> Msg {
        self.windows = windows;
        self.remote = Pane::default();
        Msg::Roots { req: self.req() }
    }

    fn separator(&self) -> &'static str {
        if self.windows { "\\" } else { "/" }
    }

    pub fn join(&self, side: Side, dir: &str, name: &str) -> String {
        match side {
            Side::Local => Path::new(dir).join(name).to_string_lossy().into_owned(),
            Side::Remote if dir.ends_with(self.separator()) => format!("{dir}{name}"),
            Side::Remote => format!("{dir}{}{name}", self.separator()),
        }
    }

    pub fn parent(&self, side: Side, path: &str) -> Option<String> {
        match side {
            Side::Local => Path::new(path).parent().map(|p| p.to_string_lossy().into_owned()),
            Side::Remote => {
                let sep = self.separator();
                let trimmed = path.trim_end_matches(sep);
                let at = trimmed.rfind(sep)?;
                let up = &trimmed[..at];
                // "/" on Unix, "C:\" on Windows.
                Some(if up.is_empty() || up.ends_with(':') { format!("{up}{sep}") } else { up.to_string() })
            }
        }
    }

    fn go(&mut self, side: Side, path: String) -> Option<Msg> {
        self.pane_mut(side).confirm = false;
        match side {
            Side::Local => {
                self.list_local(&path);
                None
            }
            Side::Remote => Some(self.list_remote(path)),
        }
    }

    pub fn open(&mut self, side: Side, path: String) -> Option<Msg> {
        let pane = self.pane_mut(side);
        if !pane.path.is_empty() && pane.path != path {
            let from = pane.path.clone();
            pane.back.push(from);
        }
        self.go(side, path)
    }

    /// Opens the folder at `index`; files do nothing.
    pub fn enter(&mut self, side: Side, index: usize) -> Option<Msg> {
        let pane = self.pane(side);
        let entry = pane.entries.get(index).filter(|e| e.is_dir)?;
        let path = self.join(side, &pane.path, &entry.name);
        self.open(side, path)
    }

    pub fn back(&mut self, side: Side) -> Option<Msg> {
        let path = self.pane_mut(side).back.pop()?;
        self.go(side, path)
    }

    pub fn up(&mut self, side: Side) -> Option<Msg> {
        let path = self.pane(side).path.clone();
        let parent = self.parent(side, &path).filter(|p| !p.is_empty())?;
        self.open(side, parent)
    }

    pub fn home(&mut self, side: Side) -> Option<Msg> {
        let root = self.pane(side).roots.first().cloned()?;
        self.open(side, root)
    }

    pub fn refresh(&mut self, side: Side) -> Option<Msg> {
        let path = self.pane(side).path.clone();
        if path.is_empty() {
            return None;
        }
        self.go(side, path)
    }

    pub fn select(&mut self, side: Side, index: usize) {
        let pane = self.pane_mut(side);
        pane.confirm = false;
        pane.selected = (index < pane.entries.len()).then_some(index);
    }

    /// The selected entry's path and name.
    pub fn selected(&self, side: Side) -> Option<(String, String)> {
        let pane = self.pane(side);
        let entry = pane.entries.get(pane.selected?)?;
        Some((self.join(side, &pane.path, &entry.name), entry.name.clone()))
    }

    /// Sends what is selected `from` one side to the folder of the other.
    pub fn transfer(&mut self, from: Side) -> Option<FileCmd> {
        let (path, name) = self.selected(from)?;
        let up = from == Side::Local;
        let into = if up { self.remote.path.clone() } else { self.local.path.clone() };
        if into.is_empty() {
            return None;
        }
        let pane = self.pane(from);
        let total = pane.selected.and_then(|i| pane.entries.get(i)).filter(|e| !e.is_dir).map(|e| e.size);
        self.next_xfer += 1;
        let xfer = self.next_xfer;
        self.transfers.push(Transfer { xfer, up, name, file: String::new(), bytes: 0, total, done: false, error: None });
        Some(if up {
            FileCmd::Upload { xfer, local: path.into(), remote_dir: into }
        } else {
            FileCmd::Download { xfer, remote: path, local_dir: PathBuf::from(into) }
        })
    }

    pub fn ask_delete(&mut self, side: Side) {
        let pane = self.pane_mut(side);
        pane.confirm = pane.selected.is_some();
    }

    pub fn delete(&mut self, side: Side) -> Option<Msg> {
        self.pane_mut(side).confirm = false;
        let (path, _) = self.selected(side)?;
        match side {
            Side::Local => {
                let failed = crate::files::remove(&path).err();
                self.refresh(side);
                if let Some(e) = failed {
                    self.local.error = Some(e.to_string());
                }
                None
            }
            Side::Remote => Some(Msg::Remove { req: self.req(), path }),
        }
    }

    pub fn mkdir(&mut self, side: Side, name: &str) -> Option<Msg> {
        let name = name.trim();
        // One folder, here: a name with a way in it is said to be wrong, and
        // the box stays for another try.
        if name.contains(['/', '\\']) {
            self.pane_mut(side).error = Some(t!("files.badName").to_string());
            return None;
        }
        self.pane_mut(side).naming = false;
        let dir = self.pane(side).path.clone();
        if name.is_empty() || dir.is_empty() {
            return None;
        }
        let path = self.join(side, &dir, name);
        match side {
            Side::Local => {
                let failed = std::fs::create_dir_all(&path).err();
                self.refresh(side);
                if let Some(e) = failed {
                    self.local.error = Some(e.to_string());
                }
                None
            }
            Side::Remote => Some(Msg::Mkdir { req: self.req(), path }),
        }
    }

    pub fn name_folder(&mut self, side: Side) {
        let pane = self.pane_mut(side);
        pane.naming = !pane.naming;
        pane.error = None;
    }

    /// An answer from the other computer; what to ask it next.
    pub fn answered(&mut self, m: Msg) -> Option<Msg> {
        match m {
            Msg::RootsList { roots, .. } => {
                let first = self.remote.path.is_empty();
                self.remote.roots = roots;
                if first {
                    let start = self.remote.roots.first().cloned()?;
                    return Some(self.list_remote(start));
                }
            }
            Msg::DirEntries { req, path, entries } if req == self.list_req => {
                self.remote.path = path;
                self.remote.entries = visible(entries);
                self.remote.selected = None;
                self.remote.error = None;
            }
            // Something changed there: list it again.
            Msg::FsOk { .. } => return self.refresh(Side::Remote),
            Msg::FsError { msg, .. } => self.remote.error = Some(msg),
            _ => {}
        }
        None
    }

    /// The session is over: what was going goes no further.
    pub fn ended(&mut self) {
        for row in self.transfers.iter_mut().filter(|t| !t.done) {
            row.done = true;
            row.error.get_or_insert_with(|| "disconnected".into());
        }
    }

    /// A transfer moved on; once it ends, its new files are listed.
    pub fn progress(&mut self, xfer: u32, file: String, bytes: u64, done: bool, error: Option<String>) -> Option<Msg> {
        let row = self.transfers.iter_mut().find(|t| t.xfer == xfer)?;
        if !file.is_empty() {
            row.file = file;
        }
        row.bytes = bytes;
        row.error = error.or(row.error.take());
        row.done = done;
        let into = if row.up { Side::Remote } else { Side::Local };
        if done { self.refresh(into) } else { None }
    }
}

pub fn size_words(bytes: u64) -> String {
    const UNITS: [&str; 5] = ["B", "KB", "MB", "GB", "TB"];
    let mut value = bytes as f64;
    let mut unit = 0;
    while value >= 1024.0 && unit < UNITS.len() - 1 {
        value /= 1024.0;
        unit += 1;
    }
    if unit == 0 { format!("{bytes} B") } else { format!("{value:.1} {}", UNITS[unit]) }
}

/// Unix seconds as "2026-12-15 14:03" on this computer's clock, whichever
/// computer the file is on.
pub fn time_words(secs: i64) -> String {
    time_words_in(secs, &chrono::Local)
}

fn time_words_in<Z: chrono::TimeZone>(secs: i64, zone: &Z) -> String
where
    Z::Offset: std::fmt::Display,
{
    // The other computer says when: past the year 9999 no clock has rules,
    // and asking for them would end the app.
    if !(1..253_402_300_800).contains(&secs) {
        return String::new();
    }
    let at = zone.timestamp_opt(secs, 0).single();
    at.map(|at| at.format("%Y-%m-%d %H:%M").to_string()).unwrap_or_default()
}

// --- the views ---------------------------------------------------------------

/// The two sides with the arrows between them, and the transfers below.
pub fn files_view(store: Store, session: Session) -> View {
    view()
        .flex_1()
        .min_h(px(0.0))
        .gap(px(10.0))
        .px(px(12.0))
        .pb(px(12.0))
        .child(
            view()
                .flex_1()
                .min_h(px(0.0))
                .flex_row()
                .gap(px(8.0))
                .child(leaning(pane(store, session, Side::Local), 11.0))
                .child(arrows(session))
                .child(leaning(pane(store, session, Side::Remote), -11.0)),
        )
        .child(transfers(session))
}

/// Leans toward the other pane until it is used: pointed at or focused. Flat
/// when motion is off. nsh gives depth to an element's children, so the
/// perspective is on a box around the pane. It turns on its outer edge, so
/// that the rest of it goes away from the eye and nothing sticks out of its
/// place.
fn leaning(pane: View, degrees: f32) -> View {
    let hinge = if degrees > 0.0 { 0.0 } else { 1.0 };
    let turned = pane
        .flex_1()
        .transform_origin(TransformOrigin { x: relative(hinge), y: relative(0.5), z: px(0.0) })
        .rotate_y(move || deg(if reduce_motion() { 0.0 } else { degrees }))
        .hover(|s| s.rotate_y(deg(0.0)))
        .focus_within(|s| s.rotate_y(deg(0.0)))
        .transition_transform()
        .eased(motion::SLOW);
    view().flex_1().min_w(px(0.0)).min_h(px(0.0)).perspective(px(1400.0)).child(turned)
}

fn arrows(session: Session) -> View {
    let files = session.files;
    let arrow = move |from: Side, which: Icon, words: fn() -> String| {
        let ready = computed(move || files.with(|f| f.pane(from).selected.is_some()));
        let button = ui::icon_button(Look::Primary, which, words, move || session.transfer(from))
            .w(px(48.0))
            .h(px(48.0))
            // Quiet while there is nothing to send: half of the coral over
            // the stage would come out brown.
            .disabled(move || !ready.get())
            .disabled_style(|s| {
                s.opacity(1.0).cursor(Cursor::Default).bg(tokens::rail).border_color(tokens::rail).text_color(tokens::stage_muted)
            })
            .test_id(&format!("transfer-{}", from.test_id()));
        ui::tip(button, move || words().into())
    };
    view()
        .flex_none()
        .justify_center()
        .gap(px(10.0))
        .child(arrow(Side::Local, Icon::Right, || t!("files.send").to_string()))
        .child(arrow(Side::Remote, Icon::Left, || t!("files.receive").to_string()))
}

fn tool(which: Icon, words: fn() -> String, press: impl Fn() + 'static) -> impl IntoElement {
    ui::tip(ui::icon_button(Look::Quiet, which, words, press), move || words().into())
}

fn pane(store: Store, session: Session, side: Side) -> View {
    let files = session.files;
    let path = computed(move || files.with(|f| f.pane(side).path.clone()));
    let naming = computed(move || files.with(|f| f.pane(side).naming));
    let error = computed(move || files.with(|f| f.pane(side).error.clone()).unwrap_or_default());
    let title = move || match side {
        Side::Local => t!("files.local").to_string(),
        Side::Remote => session.state.with(|s| s.host_name()).unwrap_or_else(|| session.label(store)),
    };
    ui::panel()
        .flex_1()
        .min_w(px(0.0))
        .min_h(px(0.0))
        .p_3()
        .gap_2()
        .test_id(&format!("files-{}", side.test_id()))
        .child(ui::subtitle(title).truncate())
        .child(
            view()
                .flex_row()
                .flex_wrap()
                .items_center()
                .child(tool(Icon::Left, || t!("files.back").to_string(), move || session.browse(|f| f.back(side))))
                .child(tool(Icon::Up, || t!("files.up").to_string(), move || session.browse(|f| f.up(side))))
                .child(tool(Icon::Home, || t!("files.home").to_string(), move || session.browse(|f| f.home(side))))
                .child(tool(Icon::Spin, || t!("toolbar.refresh").to_string(), move || session.browse(|f| f.refresh(side))))
                .child(tool(Icon::Plus, || t!("files.newFolder").to_string(), move || files.update(|f| f.name_folder(side))))
                .child(tool(Icon::Trash, || t!("peer.delete").to_string(), move || files.update(|f| f.ask_delete(side)))),
        )
        .child(ui::note(move || if path.with(|p| p.is_empty()) { "…".to_string() } else { path.get() }).truncate())
        .child(when(
            move || naming.get(),
            move || {
                let name = signal(String::new());
                let make = move || session.browse(|f| f.mkdir(side, &name.get_untracked()));
                view()
                    .flex_row()
                    .gap_2()
                    .child(
                        ui::text_box(name)
                            .flex_1()
                            .label(|| t!("files.folderName"))
                            .placeholder(|| t!("files.folderName"))
                            .auto_focus(true)
                            .test_id("folder-name")
                            .on_submit(move |_: &str| make()),
                    )
                    .child(ui::button(Look::Primary, || t!("files.create"), make))
            },
        ))
        .child(when(
            move || !error.with(|e| e.is_empty()),
            move || text(move || error.get()).text_size(px(13.0)).text_color(move || theme().destructive),
        ))
        .child(columns())
        .child(entries(session, side))
        .child(confirm_delete(session, side))
}

const MODIFIED_WIDTH: f32 = 128.0;
const SIZE_WIDTH: f32 = 76.0;

fn columns() -> View {
    let cell = |words: &'static str| ui::note(move || t!(words));
    view()
        .flex_row()
        .gap_2()
        .px(px(10.0))
        .pb(px(4.0))
        .border_b_1()
        .border_color(move || theme().border)
        .child(cell("peer.name").flex_1())
        .child(cell("files.modified").w(px(MODIFIED_WIDTH)))
        .child(cell("files.size").w(px(SIZE_WIDTH)).text_right())
}

fn entries(session: Session, side: Side) -> View {
    let files = session.files;
    let listed = computed(move || files.with(|f| f.pane(side).entries.clone()));
    let waiting = computed(move || files.with(|f| f.pane(side).path.is_empty()));
    // The box takes the focus and the keys; the rows are only pressed, so a
    // long folder is one stop for Tab.
    let holder = element_ref();
    let shown = element_ref();
    let seen = stored((0_usize, 0_usize));
    let rows = list(move || listed.with(|l| l.len()), move |at| entry_row(session, side, listed, holder, at))
        .keys(move || listed.with(|l| l.iter().map(|e| e.name.clone()).collect::<Vec<_>>()))
        .estimated_item_size(px(32.0))
        .on_viewable_items_change(move |items: &ViewableItems| {
            if let Some(range) = items.viewable {
                seen.replace(range);
            }
        })
        .element_ref(&shown)
        .flex_1()
        .min_h(px(0.0));
    let keys = move |e: &KeyEvent| {
        let count = listed.with_untracked(|l| l.len());
        let at = files.with_untracked(|f| f.pane(side).selected);
        let to = match &*e.key {
            "ArrowDown" => at.map_or(0, |i| i + 1),
            "ArrowUp" => at.map_or(0, |i| i.saturating_sub(1)),
            "Home" => 0,
            "End" => count.saturating_sub(1),
            "Enter" => {
                if let Some(index) = at {
                    session.browse(|f| f.enter(side, index));
                }
                return;
            }
            "Backspace" => return session.browse(|f| f.up(side)),
            _ => return,
        };
        if to >= count {
            return;
        }
        files.update(|f| f.select(side, to));
        let (first, last) = seen.get();
        if to <= first {
            shown.scroll_to_index(to as u32, Percentage(0.0), px(0.0), false);
        } else if to >= last {
            shown.scroll_to_index(to as u32, Percentage(1.0), px(0.0), false);
        }
    };
    view()
        .flex_1()
        .min_h(px(0.0))
        .rounded(px(radius::INNER))
        .focusable(true)
        .element_ref(&holder)
        .on_key_down(keys)
        .label(move || match side {
            Side::Local => t!("files.local"),
            Side::Remote => t!("files.receive"),
        })
        .test_id(&format!("list-{}", side.test_id()))
        .focus_visible(|s| s.outline(px(2.0)).outline_color(move || theme().ring))
        .child(rows)
        .child(when(
            move || listed.with(|l| l.is_empty()),
            move || {
                ui::note(move || if waiting.get() { t!("files.loading") } else { t!("files.emptyFolder") })
                    .absolute()
                    .left(px(10.0))
                    .top(px(8.0))
            },
        ))
}

fn entry_row(
    session: Session,
    side: Side,
    listed: Memo<Arc<Vec<FileEntry>>>,
    holder: ElementRef,
    at: Position,
) -> impl IntoElement {
    let files = session.files;
    let entry = move || listed.with(|l| l.get(at.index()).cloned());
    let dir = move || entry().is_some_and(|e| e.is_dir);
    let chosen = move || files.with(|f| f.pane(side).selected) == Some(at.index());
    let press = move |e: &PressEvent| {
        let index = untracked(|| at.index());
        holder.focus();
        // A double click opens a folder; so does a second activation.
        let again = e.clicks >= 2 || (e.clicks == 0 && files.with_untracked(|f| f.pane(side).selected) == Some(index));
        if again && untracked(dir) {
            session.browse(|f| f.enter(side, index));
        } else {
            files.update(|f| f.select(side, index));
        }
    };
    let cell = |words: Box<dyn Fn() -> String>| text(words).text_size(px(12.0)).text_color(move || theme().muted_foreground);
    view()
        .on_press(press)
        .cursor_pointer()
        .role(AccessibilityRole::Button)
        .label(move || entry().map(|e| e.name).unwrap_or_default())
        .accessibility_state(move || AccessibilityState { selected: chosen(), ..Default::default() })
        .flex_row()
        .items_center()
        .gap_2()
        .h(px(32.0))
        .px(px(10.0))
        .rounded(px(radius::INNER))
        .bg(move || if chosen() { theme().accent } else { theme().card })
        .hover(|s| s.bg(move || theme().accent))
        .transition_colors()
        .eased(motion::INSTANT)
        .child(dynamic(move || {
            let folder = dir();
            ui::icon::sized(if folder { Icon::Folder } else { Icon::File }, 16.0, 1.8)
                .text_color(move || if folder { theme().primary } else { theme().muted_foreground })
        }))
        .child(text(move || entry().map(|e| e.name).unwrap_or_default()).flex_1().min_w(px(0.0)).truncate().text_size(px(13.5)))
        .child(cell(Box::new(move || entry().map(|e| time_words(e.modified)).unwrap_or_default())).w(px(MODIFIED_WIDTH)))
        .child(
            cell(Box::new(move || entry().filter(|e| !e.is_dir).map(|e| size_words(e.size)).unwrap_or_default()))
                .w(px(SIZE_WIDTH))
                .text_right(),
        )
}

fn confirm_delete(session: Session, side: Side) -> impl IntoElement {
    let files = session.files;
    let close = move || files.update(|f| f.pane_mut(side).confirm = false);
    ui::dialog(
        move || files.with(|f| f.pane(side).confirm),
        close,
        || t!("files.confirmDelete").into(),
        move || {
            let name = files.with_untracked(|f| f.selected(side).map(|(path, _)| path).unwrap_or_default());
            view()
                .gap_3()
                .child(text(name))
                .child(
                    view()
                        .flex_row()
                        .justify_end()
                        .gap_2()
                        .child(ui::button(Look::Quiet, || t!("common.cancel"), close))
                        .child(ui::button(Look::Danger, || t!("peer.delete"), move || session.browse(|f| f.delete(side)))),
                )
        },
    )
}

fn transfers(session: Session) -> View {
    let files = session.files;
    let count = computed(move || files.with(|f| f.transfers.len()));
    ui::panel()
        .h(px(148.0))
        .flex_none()
        .p_3()
        .gap_2()
        .child(ui::subtitle(|| t!("files.transfers")))
        .child(when(move || count.get() == 0, || ui::note(|| t!("files.noTransfers"))))
        .child(
            scroll().flex_1().min_h(px(0.0)).child(each(
                // Newest first.
                move || files.with(|f| f.transfers.iter().rev().cloned().collect::<Vec<_>>()),
                |t: &Transfer| t.xfer,
                move |item: ReadSignal<Transfer>, _| transfer_row(session, item),
            )),
        )
}

fn transfer_row(session: Session, item: ReadSignal<Transfer>) -> View {
    let (xfer, up) = item.with_untracked(|t| (t.xfer, t.up));
    let done = move || item.with(|t| t.done || t.error.is_some());
    view()
        .flex_row()
        .items_center()
        .gap_2()
        .p_2()
        .mb(px(4.0))
        .rounded(px(radius::CONTROL))
        .bg(move || theme().secondary)
        .child(ui::icon::sized(if up { Icon::Up } else { Icon::Fetch }, 16.0, 1.8).text_color(move || theme().primary))
        .child(text(move || item.with(|t| t.name.clone())).w(relative(0.34)).truncate().text_size(px(13.0)))
        .child(progress(item))
        .child(
                    text(move || {
                        item.with(|t| match (&t.error, t.done) {
                            (Some(e), _) => said(e),
                            (None, true) => t!("files.done", size = size_words(t.bytes)).to_string(),
                            // In a folder, which file is going now.
                            (None, false) if t.file != t.name => format!("{}  {}", size_words(t.bytes), t.file),
                            (None, false) => size_words(t.bytes),
                        })
                    })
                    .w(relative(0.3))
                    .truncate()
                    .text_size(px(12.0))
                    .text_color(move || {
                        item.with(|t| match (&t.error, t.done) {
                            (Some(_), _) => theme().destructive,
                            (None, true) => tokens::success(),
                            (None, false) => theme().muted_foreground,
                        })
                    }),
        )
        .child(when(
            move || !done(),
            move || ui::icon_button(Look::Quiet, Icon::X, || t!("files.stop"), move || session.stop_transfer(xfer)),
        ))
}

/// The part of a file that has gone. None of a folder, whose size isn't known
/// ahead, until it has all gone.
fn part(t: &Transfer) -> f32 {
    match t.total {
        // Stopped or failed, it is done without having all gone.
        _ if t.done && t.error.is_none() => 1.0,
        Some(total) if total > 0 => (t.bytes as f32 / total as f32).min(1.0),
        _ => 0.0,
    }
}

/// What went wrong with a transfer or a listing: the engine's own words in
/// the app's language. A file's error begins with its name, and the system's
/// own words are its own; both stay as they are.
fn said(error: &str) -> String {
    match error {
        "cancelled" | "disconnected" | "file transfer isn't allowed in this session" => engine_words(error),
        _ => error.to_string(),
    }
}

/// [`part`] as a bar, following the value.
fn progress(item: ReadSignal<Transfer>) -> View {
    let part = move || item.with(part);
    view().flex_1().h(px(8.0)).rounded_full().overflow_hidden().bg(move || theme().border).child(
        view().h_full().w(move || relative(part())).bg(move || theme().primary),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_s_time_is_on_this_computer_s_clock() {
        use chrono::{FixedOffset, Local, TimeZone};
        let at = 1_765_800_000;
        assert_eq!(time_words_in(at, &FixedOffset::east_opt(7 * 3600).unwrap()), "2025-12-15 19:00");
        // Whatever zone this computer is in.
        let here = Local.timestamp_opt(at, 0).unwrap().format("%Y-%m-%d %H:%M").to_string();
        assert_eq!(time_words(at), here);
        // A time no clock has is left out, not a crash.
        assert_eq!(time_words(i64::MAX), "");
        assert_eq!(time_words(8_000_000_000_000), "");
    }

    fn entry(name: &str, is_dir: bool) -> FileEntry {
        FileEntry { name: name.into(), is_dir, size: 1, modified: 0 }
    }

    #[test]
    fn paths_climb_on_both_systems() {
        let mut files = Files::default();
        files.windows = true;
        assert_eq!(files.parent(Side::Remote, "C:\\Users\\a").as_deref(), Some("C:\\Users"));
        assert_eq!(files.parent(Side::Remote, "C:\\Users").as_deref(), Some("C:\\"));
        assert_eq!(files.join(Side::Remote, "C:\\", "x"), "C:\\x");
        files.windows = false;
        assert_eq!(files.parent(Side::Remote, "/home/a").as_deref(), Some("/home"));
        assert_eq!(files.parent(Side::Remote, "/home").as_deref(), Some("/"));
        assert_eq!(files.parent(Side::Remote, "/"), None);
    }

    #[test]
    fn a_stopped_transfer_keeps_the_bar_where_it_stopped() {
        let mut t = Transfer {
            xfer: 1,
            up: true,
            name: "a.txt".into(),
            file: "a.txt".into(),
            bytes: 25,
            total: Some(100),
            done: false,
            error: None,
        };
        assert_eq!(part(&t), 0.25);
        t.done = true;
        assert_eq!(part(&t), 1.0);
        t.error = Some("cancelled".into());
        assert_eq!(part(&t), 0.25);
    }

    #[test]
    fn a_stopped_transfer_says_so_in_the_apps_language() {
        // `t!` reads the language, which needs nsh's runtime.
        let runtime = nsh_core::element::Runtime::default();
        let _entered = runtime.enter();
        assert_eq!(said("cancelled"), t!("files.cancelled", locale = crate::i18n::current()));
        assert_eq!(said("a.txt: access denied"), "a.txt: access denied");
    }

    #[test]
    fn only_the_listing_asked_for_is_shown() {
        let mut files = Files::default();
        let Msg::Roots { req } = files.connected(false) else { panic!() };
        let Some(Msg::ListDir { req: listing, path }) = files.answered(Msg::RootsList { req, roots: vec!["/home/a".into()] })
        else {
            panic!()
        };
        assert_eq!(path, "/home/a");
        files.answered(Msg::DirEntries { req: listing + 1, path: "/x".into(), entries: vec![] });
        assert_eq!(files.remote.path, "");
        files.answered(Msg::DirEntries {
            req: listing,
            path: "/home/a".into(),
            entries: vec![entry("b.txt", false), entry(".secret", false), entry("z", true)],
        });
        let names: Vec<&str> = files.remote.entries.iter().map(|e| e.name.as_str()).collect();
        assert_eq!(names, ["z", "b.txt"]);
        // Into the folder and back.
        let Some(Msg::ListDir { path, .. }) = files.enter(Side::Remote, 0) else { panic!() };
        assert_eq!(path, "/home/a/z");
        assert!(files.enter(Side::Remote, 1).is_none());
        let Some(Msg::ListDir { path, .. }) = files.back(Side::Remote) else { panic!() };
        assert_eq!(path, "/home/a");
    }

    #[test]
    fn a_finished_transfer_lists_where_it_went() {
        let mut files = Files::default();
        files.local.path = std::env::temp_dir().to_string_lossy().into_owned();
        files.remote.path = "/in".into();
        files.remote.entries = visible(vec![entry("a.txt", false)]);
        files.select(Side::Remote, 0);
        let Some(FileCmd::Download { xfer, remote, .. }) = files.transfer(Side::Remote) else { panic!() };
        assert_eq!(remote, "/in/a.txt");
        assert!(files.progress(xfer, "a.txt".into(), 1, false, None).is_none());
        // Downloads land here, so nothing is asked of the other computer.
        assert!(files.progress(xfer, String::new(), 1, true, None).is_none());
        assert!(files.transfers[0].done);
        assert_eq!(files.transfers[0].total, Some(1));
        assert_eq!(files.transfers[0].file, "a.txt");
    }

    #[test]
    fn sizes_and_times_read_well() {
        assert_eq!(size_words(512), "512 B");
        assert_eq!(size_words(1536), "1.5 KB");
        assert_eq!(time_words(0), "");
        assert_eq!(time_words_in(1_765_800_000, &chrono::Utc), "2025-12-15 12:00");
    }
}
