//! The app's one icon family: the 24 by 24 strokes of the design prototype
//! (`docs/design/orbitdesk.html`), drawn in the text color.

use nsh_core::element::ImageSrc;
use nsh_core::prelude::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Icon {
    Cube,
    Globe,
    Screens,
    ScreenOff,
    EyeOff,
    Files,
    Ask,
    Gear,
    User,
    Copy,
    Spin,
    Shield,
    Down,
    Tick,
    Lock,
    Star,
    Cam,
    Term,
    Tunnel,
    Wake,
    Right,
    Left,
    Keys,
    Shot,
    Chat,
    X,
    Mic,
    Plus,
    Minus,
    Mail,
    Trash,
    Eye,
    Pencil,
    More,
    Folder,
    File,
    Up,
    Info,
    Record,
    Pin,
    Window,
    Play,
    Pause,
    Sound,
    Mute,
    Zap,
    Fold,
    Home,
    Fetch,
    Sort,
    Tag,
    List,
}

impl Icon {
    fn path(self) -> &'static str {
        match self {
            Icon::Cube => "M12 3l8 4.500v9L12 21l-8-4.500v-9zM4 7.500 12 12l8-4.500M12 12v9",
            Icon::Globe => "M12 21a9 9 0 1 0 0-18 9 9 0 0 0 0 18M3 12h18M12 3c3 3 3 15 0 18-3-3-3-15 0-18",
            Icon::ScreenOff => "M3 5h18v11H3zM8 20h8M4 3l16 17",
            Icon::EyeOff => "M2 12s4-7 10-7 10 7 10 7-4 7-10 7-10-7-10-7M12 15a3 3 0 1 0 0-6 3 3 0 0 0 0 6M4 4l16 16",
            Icon::Screens => "M3 5h13v9H3zM8 18h13V9",
            Icon::Files => "M4 6h6l2 2h8v11H4z",
            Icon::Ask => "M12 4v9m0 0-3-3m3 3 3-3M4 14v5h16v-5",
            Icon::Gear => "M4 7h10m4 0h2M4 17h2m4 0h10M16 5v4M8 15v4",
            Icon::User => "M12 12a4 4 0 1 0 0-8 4 4 0 0 0 0 8M4 20c1-4 4-5 8-5s7 1 8 5",
            Icon::Copy => "M8 8h11v12H8zM5 16V4h11",
            Icon::Spin => "M20 12a8 8 0 1 1-2.5-5.8M20 3v4h-4",
            Icon::Shield => "M12 3l8 3v6c0 5-4 8-8 9-4-1-8-4-8-9V6zM9 12l2 2 4-4",
            Icon::Down => "m6 9 6 6 6-6",
            Icon::Fold => "m18 15-6-6-6 6",
            Icon::Home => "M4 11 12 4l8 7v9h-5v-6H9v6H4z",
            Icon::Fetch => "M12 5v14M5 12l7 7 7-7",
            Icon::Sort => "M8 5v14m0 0-3-3m3 3 3-3M16 19V5m0 0-3 3m3-3 3 3",
            Icon::Tag => "M4 4h7l9 9-7 7-9-9zM8.5 8.5h.01",
            Icon::List => "M9 6h11M9 12h11M9 18h11M4 6h.01M4 12h.01M4 18h.01",
            Icon::Tick => "m5 12.500 4.500 4.500L19 7.500",
            Icon::Lock => "M6 11h12v9H6zM8.500 11V8a3.500 3.500 0 0 1 7 0v3",
            Icon::Star => "m12 4 2.4 5 5.6.7-4 3.9 1 5.4-5-2.7L7 19l1-5.400-4-3.900 5.600-.700z",
            Icon::Cam => "M3 7h12v10H3zM15 11l6-3v8l-6-3",
            Icon::Term => "m5 8 4 4-4 4M12 16h7",
            Icon::Tunnel => "M4 12h16M4 12l4-4M4 12l4 4M20 12l-4-4M20 12l-4 4",
            Icon::Wake => "M12 4v8M7 7a7 7 0 1 0 10 0",
            Icon::Right => "M5 12h14m-5-5 5 5-5 5",
            Icon::Left => "M19 12H5m5-5-5 5 5 5",
            Icon::Keys => "M3 7h18v10H3zM7 11h.01M11 11h.01M15 11h.01M8 14h8",
            Icon::Shot => "M4 8h4l2-3h4l2 3h4v11H4zM12 16a3 3 0 1 0 0-6 3 3 0 0 0 0 6",
            Icon::Chat => "M4 5h16v11H9l-5 4z",
            Icon::X => "M6 6l12 12M18 6 6 18",
            Icon::Mic => "M12 14a3 3 0 0 0 3-3V6a3 3 0 0 0-6 0v5a3 3 0 0 0 3 3M6 11a6 6 0 0 0 12 0M12 17v4",
            Icon::Plus => "M12 5v14M5 12h14",
            Icon::Minus => "M5 12h14",
            Icon::Mail => "M3 6h18v12H3zM3.5 6.5 12 13l8.500-6.500",
            Icon::Trash => "M4 7h16M10 11v6M14 11v6M6 7l1 13h10l1-13M9 7V4h6v3",
            Icon::Eye => "M2 12s4-7 10-7 10 7 10 7-4 7-10 7-10-7-10-7M12 15a3 3 0 1 0 0-6 3 3 0 0 0 0 6",
            Icon::Pencil => "M4 20l1-4L16 5l3 3L8 19zM14 7l3 3",
            Icon::More => "M4 12a1.2 1.2 0 1 0 2.4 0a1.2 1.2 0 1 0-2.4 0M10.8 12a1.2 1.2 0 1 0 2.4 0a1.2 1.2 0 1 0-2.4 0M17.6 12a1.2 1.2 0 1 0 2.4 0a1.2 1.2 0 1 0-2.4 0",
            Icon::Folder => "M3 6h6l2 2h10v11H3z",
            Icon::File => "M6 3h8l4 4v14H6zM14 3v4h4",
            Icon::Up => "M12 19V5M6 11l6-6 6 6",
            Icon::Info => "M12 21a9 9 0 1 0 0-18 9 9 0 0 0 0 18M12 11v5M12 8h.01",
            Icon::Record => "M12 21a9 9 0 1 0 0-18 9 9 0 0 0 0 18M12 15a3 3 0 1 0 0-6 3 3 0 0 0 0 6",
            Icon::Pin => "M9 4h6l-1 6 3 3H7l3-3zM12 13v7",
            Icon::Window => "M3 5h18v14H3zM3 9h18",
            Icon::Play => "M8 5v14l11-7z",
            Icon::Pause => "M8 5v14M16 5v14",
            Icon::Sound => "M4 9h4l5-4v14l-5-4H4zM16 9a4 4 0 0 1 0 6M19 6a8 8 0 0 1 0 12",
            Icon::Mute => "M4 9h4l5-4v14l-5-4H4zM16 9l6 6M22 9l-6 6",
            Icon::Zap => "M13 3 5 13h6l-1 8 8-10h-6z",
        }
    }
}

/// `which`, 20 points square.
pub fn icon(which: Icon) -> Svg {
    sized(which, 20.0, 1.8)
}

/// `which` at `size` points with a stroke of `width` (of its 24 units).
pub fn sized(which: Icon, size: f32, width: f32) -> Svg {
    let markup = format!(
        "<svg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 24 24' fill='none' stroke='currentColor' stroke-width='{width}' stroke-linecap='round' stroke-linejoin='round'><path d='{}'/></svg>",
        which.path()
    );
    svg(ImageSrc::svg_markup(&markup)).size(px(size)).flex_none()
}
