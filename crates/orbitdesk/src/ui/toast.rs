//! Short confirmations at the bottom of the window ("ID copied"), read out to
//! screen readers, gone on their own.

use std::time::Duration;

use nsh_base::{toast as base_toast, theme};
use nsh_core::prelude::*;

use super::{Eased, drop_shadow, motion, radius};

/// How long one stays.
const STAYS: Duration = Duration::from_millis(2600);

#[derive(Clone, Copy)]
pub struct Toasts {
    shown: Signal<Vec<(u64, SharedString)>>,
    next: Stored<u64>,
}

impl Toasts {
    pub fn new() -> Self {
        Toasts { shown: signal(Vec::new()), next: stored(0) }
    }

    pub fn say(&self, words: impl Into<SharedString>) {
        let id = self.next.with(|n| *n);
        self.next.replace(id + 1);
        let shown = self.shown;
        shown.update(|list| {
            list.push((id, words.into()));
            let extra = list.len().saturating_sub(3);
            list.drain(..extra);
        });
        set_timeout(STAYS, move || shown.update(|list| list.retain(|(other, _)| *other != id)));
    }

    /// Draws them; placed once, over the whole window.
    pub fn layer(&self) -> View {
        let shown = self.shown;
        view()
            .absolute()
            .left(px(0.0))
            .right(px(0.0))
            .bottom(px(24.0))
            .items_center()
            .gap_2()
            .child(each(
                move || shown.get(),
                |(id, _): &(u64, SharedString)| *id,
                |item: ReadSignal<(u64, SharedString)>, _| {
                    base_toast()
                        .accessibility_label(move || Some(item.get().1))
                        .child(
                            view()
                                .px(px(18.0))
                                .py(px(11.0))
                                .rounded(px(radius::CONTROL))
                                .bg(move || theme().foreground)
                                .shadow(drop_shadow())
                                .transition_all()
                                .eased(motion::FAST)
                                .child(text(move || item.get().1).text_color(move || theme().card)),
                        )
                },
            ))
    }
}

impl Default for Toasts {
    fn default() -> Self {
        Self::new()
    }
}

/// The app's toasts, provided by the root.
pub fn toasts() -> Toasts {
    use_context::<Toasts>().expect("the root provides the toasts")
}
