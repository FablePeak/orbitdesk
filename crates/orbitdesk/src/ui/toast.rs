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
    /// The root's: a toast said from a dialog or a menu outlives it, and
    /// its timer must too.
    owner: Owner,
}

impl Toasts {
    pub fn new() -> Self {
        Toasts { shown: signal(Vec::new()), next: stored(0), owner: Owner::current() }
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
        self.owner.run(|| {
            let _ = set_timeout(STAYS, move || shown.update(|list| list.retain(|(other, _)| *other != id)));
        });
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
            // Spans the window, so what lies beside a toast can still be pressed.
            .pointer_events(PointerEvents::BoxNone)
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

#[cfg(test)]
mod tests {
    use nsh_base::button;
    use nsh_engine::{EngineConfig, Root};
    use nsh_testing::Headless;

    use super::*;

    #[component]
    fn FromADialog() -> impl IntoElement {
        let toasts = Toasts::new();
        let open = signal(true);
        view()
            .child(when(
                move || open.get(),
                move || {
                    button()
                        .test_id("save")
                        // What a dialog's answer does: it closes, then confirms.
                        .on_press(move |_: &()| {
                            open.set(false);
                            toasts.say("Saved");
                        })
                        .child(text("Save"))
                },
            ))
            .child(toasts.layer())
    }

    #[test]
    fn a_toast_leaves_though_what_said_it_is_gone() {
        let mut app = Headless::start(EngineConfig::new(Root::of::<FromADialog>())).unwrap();
        app.wait_for("Save").unwrap();
        app.press("save").unwrap();
        app.wait_for("Saved").unwrap();
        app.wait_for_gone("Saved", Duration::from_secs(8)).unwrap();
    }
}
