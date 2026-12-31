//! Motion tokens (`docs/design/DESIGN.md`) and how they are applied. Nothing
//! here moves when the system, or the app's "3D scene" setting, asks for
//! still.

use nsh_core::animation::{Easing, KeyframeTiming, MotionChannel, MotionSpec};
use nsh_core::prelude::*;

/// Hover and press.
pub const INSTANT: f32 = 120.0;
/// A control's state, a popup opening.
pub const FAST: f32 = 180.0;
/// The sliding selection, a view cross-fading, a card changing.
pub const BASE: f32 = 260.0;
/// Panels tilting in.
pub const SLOW: f32 = 360.0;
/// The sign-in card turning over.
pub const FLIP: f32 = 600.0;

/// The curve everything that arrives follows, for motions.
pub const CURVE: Easing = Easing::Bezier(0.2, 0.8, 0.2, 1.0);

fn arriving(token: f32) -> MotionSpec {
    MotionSpec::new(KeyframeTiming::new(token as f32).easing(CURVE))
}

/// How a view comes in: turned 9° away, a little smaller and faint.
pub fn turn_in() -> MotionSpec {
    arriving(SLOW)
        .values(MotionChannel::Opacity, [0.0, 1.0])
        .values(MotionChannel::RotateY, [-9.0, 0.0])
        .values(MotionChannel::Scale, [0.97, 1.0])
}

/// The plate comes back up as the list goes: tilted away, then level.
pub fn tilt_up() -> MotionSpec {
    arriving(SLOW)
        .values(MotionChannel::Opacity, [0.0, 1.0])
        .values(MotionChannel::RotateX, [24.0, 0.0])
        .values(MotionChannel::Scale, [1.05, 1.0])
}

/// The list unfolds as the plate tilts away.
pub fn unfold() -> MotionSpec {
    arriving(SLOW)
        .values(MotionChannel::Opacity, [0.0, 1.0])
        .values(MotionChannel::RotateX, [-24.0, 0.0])
        .values(MotionChannel::TranslateY, [28.0, 0.0])
}

/// One shake of 6 points, for a code that is wrong.
pub fn shake() -> MotionSpec {
    MotionSpec::new(KeyframeTiming::new(BASE).easing(CURVE))
        .values(MotionChannel::TranslateX, [0.0, -6.0, 6.0, -6.0, 6.0, 0.0])
}

/// The duration to use: zero when motion is off.
pub fn ms(token: f32) -> f32 {
    if reduce_motion() { 0.0 } else { token }
}

/// Transitions on the app's curve, which everything that arrives follows.
pub trait Eased: Styled + Sized {
    fn eased(self, token: f32) -> Self {
        self.duration(move || ms(token)).ease_bezier(0.2, 0.8, 0.2, 1.0)
    }
}

impl<T: Styled> Eased for T {}
