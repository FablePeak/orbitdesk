//! The app's screens, in nsh. `ui` holds the controls they are made of; the
//! engine stays in the rest of the crate.

mod brand;
mod browse;
mod browse_view;
mod connection;
mod home;
mod incoming;
mod job;
mod peers;
mod recordings;
mod redraw;
pub use redraw::Watch;
mod scene;
mod session;
mod settings;
mod shell;
mod sign_in;
mod store;
mod tray;
pub use tray::open_hidden;
mod updates;

#[cfg(test)]
mod flows;
#[cfg(test)]
mod organization;
#[cfg(test)]
pub(crate) mod testing;

use std::sync::{Arc, Mutex};

use nsh_core::desktop::WindowAttributes;
use nsh_core::element::desktop::{current_window, on_app_quit, window as app_window};
use nsh_core::element::set_color_scheme;
use nsh_core::i18n::{Translations, set_locale};
use nsh_core::platform::{Appearance, Locale};
use nsh_core::prelude::*;

#[cfg(target_os = "linux")]
use nsh_platform_linux as platform;
#[cfg(target_os = "macos")]
use nsh_platform_macos as platform;
#[cfg(windows)]
use nsh_platform_windows as platform;

use self::store::{Place, Store};
use crate::{config::ThemePref, core::CoreRef, i18n, ui};

/// Every language, merged from `locales/` by the build script.
const TRANSLATIONS: &str = include_str!(concat!(env!("OUT_DIR"), "/translations.json"));
const APP_ID: &str = "io.github.fablepeak.orbitdesk";
const SIZE: (i32, i32) = (1120, 720);
const MIN_SIZE: (f32, f32) = (880.0, 560.0);

/// The running engine.
#[derive(Clone)]
struct Handle(CoreRef);

impl PartialEq for Handle {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }
}

/// Engines given to [`root`]. A component's props are plain values, so the
/// root component is told which engine by its place here.
static ENGINES: Mutex<Vec<CoreRef>> = Mutex::new(Vec::new());

/// The interface's face, Be Vietnam Pro, in the four weights the screens ask
/// for. Its licence (SIL Open Font License) lies beside the files, and every
/// package carries it.
const FACES: [&[u8]; 4] = [
    include_bytes!("../../assets/fonts/bevietnampro/BeVietnamPro-Regular.ttf"),
    include_bytes!("../../assets/fonts/bevietnampro/BeVietnamPro-Medium.ttf"),
    include_bytes!("../../assets/fonts/bevietnampro/BeVietnamPro-SemiBold.ttf"),
    include_bytes!("../../assets/fonts/bevietnampro/BeVietnamPro-Bold.ttf"),
];

/// The app's root, over the running engine.
pub fn root(core: CoreRef) -> platform::Root {
    let provision = core.cfg().provision;
    brand::init(&provision);
    let accent = provision.accent;
    let engine = {
        let mut engines = ENGINES.lock().unwrap();
        engines.push(core);
        engines.len() as u32 - 1
    };
    let mut root = platform::Root::new::<App>(move || AppProps { engine: engine.into() })
        .app_id(APP_ID)
        .translations(Translations::from_json(TRANSLATIONS).expect("the build checked the locale files"));
    for face in FACES {
        root = root.font(face);
    }
    ui::theme::install(root, accent.as_deref())
}

/// Opens the window and runs the interface until the app quits.
pub fn run(core: CoreRef) -> anyhow::Result<()> {
    core.ui.store(true, std::sync::atomic::Ordering::Relaxed);
    let root = root(core);
    let options = platform::AppOptions {
        title: brand::name(),
        app_id: APP_ID.into(),
        size: SIZE,
        ..Default::default()
    };
    // On Windows the run doesn't return: the process exits with the app.
    let _ = platform::run_app(platform::AppSource::Rust(root), options);
    Ok(())
}

/// `hides`: a press on close only puts the window away (see [`tray`]).
fn attributes(hides: bool) -> WindowAttributes {
    let mut window = WindowAttributes::default();
    window.close_on_press = Some(!hides);
    window.min_size = Some(Some(size(px(MIN_SIZE.0), px(MIN_SIZE.1))));
    window
}

/// Shows the app in the saved language; empty follows the system.
fn speak(code: &str) {
    i18n::set(code);
    set_locale(Locale::parse(i18n::current()));
}

/// Light, dark or as the system is.
fn apply_theme(pref: ThemePref) {
    set_color_scheme(match pref {
        ThemePref::System => Appearance::System,
        ThemePref::Light => Appearance::Light,
        ThemePref::Dark => Appearance::Dark,
    });
}

#[derive(Clone, PartialEq, Props)]
pub struct AppProps {
    pub engine: Prop<u32>,
}

#[component]
pub fn App(props: AppProps) -> impl IntoElement {
    let core = ENGINES.lock().unwrap()[props.engine.get_untracked() as usize].clone();
    let toasts = ui::Toasts::new();
    let store = Store::new(core, toasts);
    speak(&store.cfg.get_untracked().language);
    apply_theme(store.cfg.get_untracked().theme);
    provide_context(store);
    provide_context(toasts);
    store.watch();
    // Only the running app asks GitHub: a test has no window of its own.
    if store.core().ui.load(std::sync::atomic::Ordering::Relaxed) {
        updates::check(store, false);
    }
    redraw::watch(store);
    // Quitting ends the sessions that are to lock this computer first. nsh gives
    // what a quit listener returns 200 ms, so the waiting is done before that.
    on_app_quit({
        let core = store.core();
        move || {
            core.end_for_quit_blocking();
            async {}
        }
    });
    // The main window, and beside it the sessions that have their own: those
    // stay when the main one is closed.
    dynamic(move || {
        // New windows, when the old ones can't be drawn any more.
        let made = store.redraws.get();
        let main = app_window()
            .id(redraw::id("main", made))
            .title(brand::name())
            .default_size(size(px(SIZE.0 as f32), px(SIZE.1 as f32)))
            .attributes(move || attributes(tray::keeps_running(store)))
            .content(move || {
                tray::attach(store, current_window());
                view()
                    .flex_1()
                    .font_family("Be Vietnam Pro")
                    .child(shell::shell(|place| match place {
                        Place::Home => home::home().into_element(),
                        Place::Sessions => session::sessions().into_element(),
                        Place::Incoming => incoming::incoming(false).into_element(),
                        Place::Settings => settings::settings().into_element(),
                        Place::Files => session::file_sessions().into_element(),
                        Place::Recordings => recordings::recordings().into_element(),
                        Place::SignIn => sign_in::sign_in().into_element(),
                    }))
                    .child(toasts.layer())
                    .child(connection::connection_window(store))
            });
        vec![main.into_element(), session::windows(store)]
    })
}

