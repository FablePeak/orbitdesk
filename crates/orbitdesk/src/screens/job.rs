//! Work on the engine's runtime whose answer comes back to the screen that
//! asked, unless that screen is gone by then.

use std::future::Future;

use nsh_core::prelude::*;

use crate::core::CoreRef;

/// Made in a component's body: an answer arriving after it is disposed is
/// dropped, so it can't write signals that are gone.
#[derive(Clone, Copy)]
pub struct Jobs(Owner);

impl Jobs {
    pub fn new() -> Self {
        Jobs(Owner::current())
    }

    /// For work that outlives the screen that starts it.
    pub fn of(owner: Owner) -> Self {
        Jobs(owner)
    }

    /// Runs `future` on the UI thread.
    pub fn later(&self, future: impl Future<Output = ()> + 'static) {
        self.0.run(move || {
            spawn(future);
        });
    }

    /// Runs `job` and hands its answer to `then` on the UI thread (`None`
    /// if the job panicked).
    pub fn run<T: Send + 'static>(
        &self,
        core: &CoreRef,
        job: impl Future<Output = T> + Send + 'static,
        then: impl FnOnce(Option<T>) + 'static,
    ) {
        let handle = core.rt.spawn(job);
        self.0.run(move || {
            spawn(async move { then(handle.await.ok()) });
        });
    }
}
