//! The app's styled controls over nsh's base ones. Screens are made of these
//! and of layout elements only; colors, radii and motion live here.

mod button;
mod chip;
mod dialog;
mod field;
pub mod icon;
pub mod motion;
mod popup;
mod rows;
mod sections;
mod segmented;
mod slider;
mod surface;
mod switch;
pub mod theme;
mod tip;
mod toast;

pub use button::{Look, button, icon_button, icon_text_button, lit_button, stage_toggle, swap_button};
pub use chip::{chip, chosen_color, color_option, tag_color};
pub use dialog::dialog;
pub use field::{password_box, text_box};
pub use icon::{Icon, icon};
pub use motion::Eased;
pub use popup::{Entry, context, menu, menu_then, pick};
pub use rows::{managed, option_row};
pub use sections::sections;
pub use segmented::{choice, compact, segmented, segmented_icons};
pub use slider::slider;
pub use surface::{badge, dot, drop_shadow, note, or_rule, panel, separator, stage_dot, subtitle, title};
pub use switch::switch;
pub use tip::tip;
pub use toast::{Toasts, toasts};

/// The app's mark: the tray's icon.
pub const MARK: &str = include_str!("mark.svg");

/// Corner radii.
pub mod radius {
    pub const PANEL: f32 = 20.0;
    pub const POPUP: f32 = 16.0;
    pub const CONTROL: f32 = 12.0;
    /// Inside a segmented control or a popup.
    pub const INNER: f32 = 10.0;
}
