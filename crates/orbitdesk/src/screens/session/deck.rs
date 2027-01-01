//! Every open session as a deck: the chosen one flat in the middle, the
//! others standing beside it at an angle. Choosing another turns it flat;
//! choosing the flat one opens it.

use nsh_base::theme;
use nsh_core::element::{AdaptiveColor, ImageSrc, ResizeMode};
use nsh_core::prelude::*;

use super::{PICTURE_WAIT, Session, has_screen, view::kind_icon};
use crate::screens::store::Store;
use crate::ui::{self, Eased, motion, radius, theme as tokens};

/// How far the cards at the sides are turned, in degrees.
const TURN: f32 = 46.0;
/// The widest a thumbnail is kept.
const THUMB: u32 = 960;

/// Where a card stands.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Stand {
    /// Aside of the middle, in card widths.
    x: f32,
    scale: f32,
    /// Degrees about the upright axis.
    turn: f32,
    /// Above the cards with less.
    z: i32,
}

/// The place of the card `from` places after the chosen one (before it, when
/// negative).
fn stand(from: i32) -> Stand {
    if from == 0 {
        return Stand { x: 0.0, scale: 1.0, turn: 0.0, z: 100 };
    }
    let (side, further) = (from.signum() as f32, (from.abs() - 1) as f32);
    Stand {
        x: side * (0.6 + 0.09 * further),
        scale: (0.74 - 0.06 * further).max(0.5),
        turn: -side * TURN,
        z: 100 - from.abs(),
    }
}

/// The card's size in an `area`: 16 by 10, leaving room beside it.
fn card_size(area: (f32, f32)) -> (f32, f32) {
    let width = (area.0 * 0.68).min(1080.0).min((area.1 - 24.0) * 1.6).max(0.0);
    (width, width / 1.6)
}

/// How much a card of `size` grows to fill the `area`.
fn grown(area: (f32, f32), size: (f32, f32)) -> f32 {
    if size.0 <= 0.0 || size.1 <= 0.0 {
        return 1.0;
    }
    (area.0 / size.0).min(area.1 / size.1)
}

/// The card a key moves to from the card `at` of `count`, if it moves.
fn step(key: &str, at: usize, count: usize) -> Option<usize> {
    let to = match key {
        "ArrowLeft" => at.checked_sub(1)?,
        "ArrowRight" => at + 1,
        "Home" => 0,
        "End" => count.checked_sub(1)?,
        _ => return None,
    };
    (to < count && to != at).then_some(to)
}

pub fn deck(store: Store, listed: Memo<Vec<Session>>, front: Memo<Option<Session>>) -> View {
    let area = signal((0.0_f32, 0.0_f32));
    // Card pictures still loading.
    let loading = signal(0_usize);
    let all = store.sessions;
    let cards = view()
        .absolute()
        .inset_0()
        .child(each(
            move || listed.get(),
            |s: &Session| s.id,
            move |item: ReadSignal<Session>, _| card(store, item.get_untracked(), listed, front, area, loading),
        ));
    let leaving = all.leaving;
    // It is seen once it is laid out and its cards have their pictures; until
    // then what was there stays in sight. A picture that doesn't load holds it
    // back only so long.
    let seen = all.seen;
    effect(move || {
        if area.get().0 > 0.0 && loading.get() == 0 {
            seen.set(true);
        }
    });
    let _ = set_timeout(PICTURE_WAIT, move || seen.set(true));
    cleanup(move || seen.set(false));
    view()
        .absolute()
        .inset_0()
        .overflow_hidden()
        .opacity(move || if seen.get() || leaving.get() { 1.0_f32 } else { 0.0 })
        // Left: nothing of what comes under it shows until the card is there.
        .style_when(move || leaving.get(), |s| s.bg(tokens::stage).pointer_events(PointerEvents::None))
        .on_layout(move |b: &Bounds<Points>| area.set((b.size.width.0, b.size.height.0)))
        // The keys only move between the cards and leave; opening one takes a
        // press of it, so an arrow never does it by accident.
        .on_key_down(move |e: &KeyEvent| {
            if e.key == "Escape" {
                all.leave_deck();
                return;
            }
            let ids = untracked(|| listed.with(|l| l.iter().map(|s| s.id).collect::<Vec<_>>()));
            let at = untracked(|| front.get()).and_then(|f| ids.iter().position(|id| *id == f.id)).unwrap_or(0);
            if let Some(to) = step(&e.key, at, ids.len()) {
                all.front.set(ids[to]);
            }
        })
        .test_id("deck")
        .child(cards)
}

fn card(
    store: Store,
    session: Session,
    listed: Memo<Vec<Session>>,
    front: Memo<Option<Session>>,
    area: Signal<(f32, f32)>,
    loading: Signal<usize>,
) -> View {
    let all = store.sessions;
    let chosen = computed(move || front.get().is_some_and(|s| s.id == session.id));
    let size = computed(move || card_size(area.get()));
    let leaving = all.leaving;
    let place = computed(move || {
        let at = |id: u64| listed.with(|l| l.iter().position(|s| s.id == id)).unwrap_or(0) as i32;
        let stand = stand(front.get().map_or(0, |f| at(session.id) - at(f.id)));
        match stand.x == 0.0 && leaving.get() {
            true => Stand { scale: grown(area.get(), size.get()), ..stand },
            false => stand,
        }
    });
    let kind = session.state.with_untracked(|s| s.kind);
    let state = session.state;
    let status = move || {
        state.with(|s| {
            if s.closed.is_some() {
                t!("session.disconnected")
            } else if !s.connected {
                t!("session.connecting")
            } else {
                String::new()
            }
        })
    };
    // The other computer's screen as it was when the deck opened.
    let thumbnail = has_screen(kind).then(|| session.picture().snapshot()).flatten().and_then(|(w, h, rgba)| {
        let full = image::RgbaImage::from_raw(w as u32, h as u32, rgba)?;
        let width = full.width().min(THUMB);
        let height = (full.height() * width / full.width()).max(1);
        let small = image::imageops::thumbnail(&full, width, height);
        Some(ImageSrc::rgba(width, height, small.into_raw()))
    });
    let face = match thumbnail {
        Some(picture) => {
            loading.update(|n| *n += 1);
            image(picture)
                .on_load_end(move |_: &()| loading.update(|n| *n = n.saturating_sub(1)))
                .absolute()
                .inset_0()
                .object_fit(ResizeMode::Contain)
                .into_element()
        }
        None => view()
            .absolute()
            .inset_0()
            .items_center()
            .justify_center()
            .gap_2()
            .child(ui::icon::sized(kind_icon(kind), 56.0, 1.4).text_color(tokens::stage_foreground))
            .child(text(move || session.label(store)).font_weight(FontWeight::SEMIBOLD).text_color(tokens::stage_foreground))
            .child(text(status).text_size(px(13.0)).text_color(tokens::stage_muted))
            .into_element(),
    };
    let caption = move || {
        let status = status();
        if status.is_empty() { session.label(store) } else { format!("{}  ·  {status}", session.label(store)) }
    };
    // A screen is framed in black; the rest are panels of the stage's colors,
    // with an edge that tells them from the rail.
    type Color = fn() -> AdaptiveColor;
    let (frame, fill): (Color, Color) =
        if has_screen(kind) { (tokens::screen, tokens::screen) } else { (tokens::rail_selected, tokens::rail) };
    // The chosen card holds the focus, so the keys act on it.
    let held = element_ref();
    effect(move || {
        if chosen.get() {
            after_answer(move || held.focus());
        }
    });
    let button = view()
        .cursor_pointer()
        .on_press(move |_: &PressEvent| {
            if chosen.get_untracked() {
                all.leave_deck();
            } else if all.get(session.id).is_some() {
                all.front.set(session.id);
            }
        })
        .role(AccessibilityRole::Button)
        .accessibility_state(move || AccessibilityState { selected: chosen.get(), ..Default::default() })
        .focusable(move || chosen.get())
        .element_ref(&held)
        .label(move || session.label(store))
        .size_full()
        .relative()
        .overflow_hidden()
        .rounded(px(radius::PANEL))
        .border(px(8.0))
        .border_color(frame)
        .bg(fill)
        .shadow_lg()
        .opacity(move || if leaving.get() && !chosen.get() { 0.0_f32 } else { 1.0 })
        .scale(move || place.get().scale)
        .rotate_y(move || deg(place.get().turn))
        .transition_all()
        .eased(motion::SLOW)
        .focus_visible(|s| s.outline(px(3.0)).outline_color(move || theme().ring).outline_offset(px(2.0)))
        .child(face)
        // The other faces already say which session they are.
        .child(when(
            move || has_screen(kind) && !chosen.get(),
            move || {
                view()
                    .absolute()
                    .left(px(0.0))
                    .right(px(0.0))
                    .bottom(px(0.0))
                    // Middle: a side card shows only its inner half.
                    .items_center()
                    .px_4()
                    .py_2()
                    .bg(tokens::rail)
                    .child(text(caption).truncate().font_weight(FontWeight::SEMIBOLD).text_color(tokens::stage_foreground))
            },
        ));
    // Depth is given to what is inside, so the card turns in a box of its own.
    view()
        .absolute()
        .left(move || px((area.get().0 - size.get().0) / 2.0))
        .top(move || px((area.get().1 - size.get().1) / 2.0))
        .w(move || px(size.get().0))
        .h(move || px(size.get().1))
        .z_index(move || place.get().z)
        .perspective(px(1300.0))
        .translate_x(move || px(place.get().x * size.get().0))
        .transition_transform()
        .eased(motion::SLOW)
        .child(button)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_chosen_card_is_flat_and_the_others_turn_in_beside_it() {
        assert_eq!(stand(0), Stand { x: 0.0, scale: 1.0, turn: 0.0, z: 100 });
        let (left, right) = (stand(-1), stand(1));
        assert_eq!((left.x, left.turn), (-right.x, -right.turn));
        assert!(right.x > 0.0 && right.turn < 0.0 && right.scale < 1.0);
        // Further out, lower.
        assert!(stand(2).x > right.x && stand(2).z < right.z);
    }

    #[test]
    fn keys_move_between_the_cards_without_wrapping() {
        assert_eq!(step("ArrowRight", 0, 3), Some(1));
        assert_eq!(step("ArrowRight", 2, 3), None);
        assert_eq!(step("ArrowLeft", 0, 3), None);
        assert_eq!(step("End", 0, 3), Some(2));
        assert_eq!(step("Home", 0, 3), None);
        assert_eq!(step("Enter", 0, 3), None);
    }

    #[test]
    fn a_card_fits_the_area_with_room_beside_it() {
        assert_eq!(card_size((1000.0, 800.0)), (680.0, 425.0));
        // A low area decides by its height.
        assert_eq!(card_size((1000.0, 424.0)), (640.0, 400.0));
        assert_eq!(card_size((0.0, 0.0)), (0.0, 0.0));
    }
}
