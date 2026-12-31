//! The sessions opened from here.

use nsh_core::prelude::*;
use orbitdesk_proto::msg::SessionKind;

use crate::ui;

/// Opens a session with `id` (`password` when one is already known).
pub fn open(id: String, password: String, kind: SessionKind) {
    tracing::warn!("sessions are not in this interface yet: {id} {kind:?} ({} characters of password)", password.len());
}

/// The sessions place.
pub fn sessions() -> View {
    view().flex_1().items_center().justify_center().child(ui::panel().child(ui::title(|| t!("rail.sessions"))))
}
