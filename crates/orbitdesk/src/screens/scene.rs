//! Home's 3D scene: this computer in the middle of a plate, the computers it
//! can reach on rings around it, their names over them. `scene.wgsl` draws the
//! picture; the camera here is the same one, so the names land on it. Nothing
//! moves by itself: frames run only while something is changing.

use std::f32::consts::{PI, TAU};

use nsh_base::{button, theme};
use nsh_core::prelude::*;
use nsh_core::shader::{Shader, UniformValue};

use crate::ui::{self, Eased, motion, radius};

const SHADER: &str = include_str!("scene.wgsl");

/// The rings' radii, as the shader draws them.
const RINGS: [f32; 3] = [2.15, 3.35, 4.6];
/// Screens' colors, one per computer.
const SCREENS: [[f32; 3]; 6] = [
    [0.98, 0.62, 0.28],
    [0.30, 0.78, 0.62],
    [0.95, 0.45, 0.52],
    [0.36, 0.66, 0.95],
    [0.93, 0.80, 0.36],
    [0.60, 0.80, 0.90],
];
/// The most computers on the plate, besides this one.
pub const MOST: usize = 15;
const PITCH: f32 = 0.56;
/// How far left of dead ahead the chosen computer stands.
const FRONT: f32 = 0.18;
const DISTANCE: f32 = 13.2;

/// What a computer is called aloud: its name and whether it is online, which
/// nobody can say of one reached by its address.
fn said(name: &str, id: &str, online: bool) -> String {
    if crate::controller::parse_direct(id).is_some() {
        return name.to_string();
    }
    let state = if online { t!("home.online") } else { t!("home.offline") };
    format!("{name}, {state}")
}

/// What lies over the plate: nothing is named under it.
#[derive(Clone, Copy, Default, PartialEq)]
pub struct Covered {
    /// The panels down the left side.
    pub left: f32,
    /// The bar along the top.
    pub top: f32,
    /// The chosen one's card in the bottom right corner: its width and height.
    pub corner: (f32, f32),
}

/// A computer to stand on the plate.
#[derive(Clone, PartialEq)]
pub struct Body {
    pub id: String,
    pub name: String,
    pub online: bool,
    /// A session with it is open.
    pub open: bool,
}

/// Where the camera looks from: the plate's middle on screen, how large, how
/// steep and how far.
#[derive(Clone, Copy, PartialEq)]
struct Camera {
    mid: (f32, f32),
    zoom: f32,
    pitch: f32,
    distance: f32,
}

impl Camera {
    /// Home's: the plate right of the panels that lie over its left side.
    fn home((width, height): (f32, f32), covered_left: f32) -> Self {
        let free = (width - covered_left).max(width * 0.5);
        // With nothing over it, the middle.
        let side = match () {
            _ if covered_left <= 0.0 => 0.5,
            // Left of the middle: the chosen computer's card stands at the right.
            _ if width > 1100.0 => 0.42,
            _ if width > 900.0 => 0.37,
            _ => 0.34,
        };
        Camera {
            mid: (width - free + free * side, height * 0.5),
            zoom: (height * 0.72).min(free * 0.62),
            pitch: PITCH,
            distance: DISTANCE,
        }
    }

    /// Where a point of the scene falls on screen, and how large a unit is
    /// there.
    fn project(&self, x: f32, y: f32, z: f32) -> (f32, f32, f32) {
        let (sp, cp) = self.pitch.sin_cos();
        let (vy, vz) = (y - sp * self.distance, z - cp * self.distance);
        let depth = -vy * sp - vz * cp;
        let scale = 2.6 / depth * self.zoom;
        (self.mid.0 + x * scale, self.mid.1 - (vy * cp - vz * sp) * scale, scale)
    }
}

struct Mover {
    body: Body,
    /// Size now; 0 is not there.
    size: f32,
    radius: f32,
    angle: f32,
    ring: f32,
    place: f32,
    leaving: bool,
}

#[derive(Default)]
struct World {
    movers: Vec<Mover>,
    camera: Option<Camera>,
    spin: f32,
    want: f32,
    chosen: Option<String>,
    view: (f32, f32),
    covered: Covered,
    drag: Option<f32>,
    running: bool,
    /// The setting asks for the picture without the movement.
    still: bool,
    /// A picture has been drawn.
    drawn: bool,
}

/// A name over (or under) a computer.
#[derive(Clone, PartialEq, Default)]
struct Tag {
    id: String,
    name: SharedString,
    online: bool,
    chosen: bool,
    /// The box of the screen, which is what a press lands on.
    x: f32,
    y: f32,
    width: f32,
    height: f32,
    /// The name's top, from the box's, and its middle, from the box's middle.
    label: f32,
    aside: f32,
    named: bool,
}

#[derive(Clone, PartialEq, Default)]
struct Frame {
    mid: [f32; 2],
    zoom: f32,
    pitch: f32,
    distance: f32,
    spin: f32,
    mark: [f32; 3],
    bodies: Vec<[f32; 4]>,
    looks: Vec<[f32; 4]>,
    moving: bool,
    tags: Vec<Tag>,
    /// Where "This computer" goes, when nothing stands in front of it.
    mine: Option<(f32, f32)>,
}

/// So few that they all stand on the inner ring, evenly round it: further out
/// they would pass under the panels, the card or the bar.
const FEW: usize = 5;

/// Where each computer stands. A few share the inner ring; of more, the online
/// ones alternate between the inner two rings and the offline ones are on the
/// outer one.
fn arrange(online: &[bool]) -> Vec<(f32, f32)> {
    let ring_of: Vec<usize> = {
        let mut up = 0;
        online
            .iter()
            .map(|on| {
                if *on {
                    up += 1;
                    (up - 1) % 2
                } else {
                    2
                }
            })
            .collect()
    };
    let start = [0.0, 1.05, 0.5];
    let mut taken = [0usize; 3];
    let count = |ring: usize| ring_of.iter().filter(|r| **r == ring).count();
    ring_of
        .iter()
        .enumerate()
        .map(|(at, &ring)| {
            if online.len() <= FEW {
                return (RINGS[0], at as f32 * TAU / online.len() as f32);
            }
            let i = taken[ring];
            taken[ring] += 1;
            (RINGS[ring], start[ring] + i as f32 * TAU / count(ring) as f32)
        })
        .collect()
}

/// The shortest way from one angle to another.
fn turn_to(from: f32, to: f32) -> f32 {
    let d = (to - from).rem_euclid(TAU);
    if d > PI { d - TAU } else { d }
}

fn toward(value: &mut f32, goal: f32, share: f32, close: f32) -> bool {
    if (goal - *value).abs() < close {
        *value = goal;
        false
    } else {
        *value += (goal - *value) * share;
        true
    }
}

fn color_of(id: &str) -> [f32; 3] {
    let sum = id.bytes().fold(0usize, |a, b| a.wrapping_mul(31).wrapping_add(b as usize));
    SCREENS[sum % SCREENS.len()]
}

impl World {
    fn set(&mut self, bodies: Vec<Body>, chosen: Option<String>) {
        let bodies: Vec<Body> = bodies.into_iter().take(MOST).collect();
        let online: Vec<bool> = bodies.iter().map(|b| b.online).collect();
        let places = arrange(&online);
        for mover in &mut self.movers {
            mover.leaving = !bodies.iter().any(|b| b.id == mover.body.id);
        }
        for (body, (ring, place)) in bodies.into_iter().zip(places) {
            match self.movers.iter_mut().find(|m| m.body.id == body.id) {
                Some(mover) => {
                    (mover.body, mover.ring, mover.place) = (body, ring, place);
                }
                None => self.movers.push(Mover { body, size: 0.0, radius: ring, angle: place, ring, place, leaving: false }),
            }
        }
        // The plate turns so the chosen one comes to the front.
        if chosen != self.chosen {
            if let Some(mover) = self.movers.iter().find(|m| Some(&m.body.id) == chosen.as_ref()) {
                self.want = self.spin + turn_to(self.spin, -mover.place - FRONT);
            }
        }
        self.chosen = chosen;
    }

    /// A drag let go at `speed` radians a second: the plate goes on a little
    /// and stops with the computer nearest the front there, which it returns.
    fn settle(&mut self, speed: f32) -> Option<String> {
        let carried = self.spin + speed.clamp(-8.0, 8.0) * 0.15;
        let (id, want) = self
            .movers
            .iter()
            .filter(|m| !m.leaving)
            .map(|m| (m.body.id.clone(), carried + turn_to(carried, -m.place - FRONT)))
            .min_by(|a, b| (a.1 - carried).abs().total_cmp(&(b.1 - carried).abs()))?;
        self.want = want;
        self.chosen = Some(id.clone());
        Some(id)
    }

    /// Moves everything `dt` seconds on and says what to draw.
    fn step(&mut self, dt: f32) -> Frame {
        let ease = |rate: f32| 1.0 - (-dt * rate).exp();
        let mut moving = toward(&mut self.spin, self.want, ease(9.0), 0.0006);
        let goal = Camera::home(self.view, self.covered.left);
        let mut camera = self.camera.unwrap_or(goal);
        moving |= toward(&mut camera.mid.0, goal.mid.0, ease(8.0), 0.3);
        moving |= toward(&mut camera.mid.1, goal.mid.1, ease(8.0), 0.3);
        moving |= toward(&mut camera.zoom, goal.zoom, ease(8.0), 0.3);
        self.camera = Some(camera);
        for mover in &mut self.movers {
            let size = match () {
                _ if mover.leaving => 0.0,
                _ if Some(&mover.body.id) == self.chosen.as_ref() => 1.16,
                _ => 1.0,
            };
            moving |= toward(&mut mover.size, size, ease(11.0), 0.002);
            moving |= toward(&mut mover.radius, mover.ring, ease(9.0), 0.002);
            let mut left = turn_to(mover.angle, mover.place);
            let before = left;
            moving |= toward(&mut left, 0.0, ease(9.0), 0.0008);
            mover.angle += before - left;
        }
        self.movers.retain(|m| !(m.leaving && m.size == 0.0));
        self.frame(camera, moving)
    }

    fn frame(&self, camera: Camera, moving: bool) -> Frame {
        let mut frame = Frame {
            mid: [camera.mid.0, camera.mid.1],
            zoom: camera.zoom,
            pitch: camera.pitch,
            distance: camera.distance,
            spin: self.spin,
            mark: [0.0; 3],
            // This computer, on its stand in the middle.
            bodies: vec![[0.0, 0.0, 1.18, 0.0]],
            looks: vec![[1.0, 0.62, 0.48, 1.0]],
            moving,
            tags: Vec::new(),
            mine: None,
        };
        let (_, cp) = camera.pitch.sin_cos();
        let mut placed = Vec::new();
        for mover in &self.movers {
            if mover.size < 0.03 {
                continue;
            }
            let angle = mover.angle + self.spin;
            let (x, z) = (mover.radius * angle.sin(), mover.radius * angle.cos());
            let chosen = Some(&mover.body.id) == self.chosen.as_ref();
            if chosen {
                frame.mark = [x, z, 1.0];
            }
            let kind = match () {
                _ if mover.body.open => 2.0,
                _ if mover.body.online => 1.0,
                _ => 0.0,
            };
            let [r, g, b] = if mover.body.online { color_of(&mover.body.id) } else { [0.6; 3] };
            frame.bodies.push([x, z, mover.size, x.atan2(cp * camera.distance - z) * 0.8]);
            frame.looks.push([r, g, b, kind]);
            placed.push((mover, chosen, x, z));
        }
        let fronted = self
            .movers
            .iter()
            .any(|m| Some(&m.body.id) == self.chosen.as_ref() && m.ring < 3.0 && (m.angle + self.spin).cos() > 0.75);
        if !fronted {
            let at = camera.project(0.0, 0.0, 1.02);
            frame.mine = Some((at.0, at.1 + 4.0));
        }
        // Names, front first after the chosen one; a name that would cover
        // another, or a screen, goes above its computer, or waits.
        placed.sort_by(|a, b| b.1.cmp(&a.1).then(b.3.total_cmp(&a.3)));
        // This computer's screen first, then theirs.
        let mut screens = vec![own_screen(&camera)];
        screens.extend(placed.iter().map(|(m, _, x, z)| screen(&camera, *x, 0.0, *z, m.size)));
        let (wide, high) = self.view;
        let Covered { left, top: bar, corner } = self.covered;
        let card: Area = (wide - corner.0, high - corner.1, wide, high);
        // "This computer" is a name too.
        let mut names: Vec<Area> = frame.mine.iter().map(|&(x, y)| (x - 48.0, y, x + 48.0, y + 18.0)).collect();
        for (at, (mover, chosen, x, z)) in placed.into_iter().enumerate() {
            let foot = camera.project(x, 0.0, z);
            let top = camera.project(x, 0.95 * mover.size, z);
            let width = 1.02 * mover.size * foot.2;
            let height = foot.1 - top.1;
            let below = if chosen { camera.project(x, 0.0, z + 0.66).1 - foot.1 + 2.0 } else { 4.0 + 0.16 * foot.2 * mover.size };
            let half = mover.body.name.chars().count().min(24) as f32 * 4.0 + 8.0;
            // Moved in from an edge, while it still reaches its computer.
            let middle = foot.0.max(left + half).min(wide - half);
            let clear = |x: f32, y: f32| {
                let area: Area = (x - half, y, x + half, y + 20.0);
                let taken = overlaps(area, card) || names.iter().any(|&n| overlaps(area, n));
                // Nor under the panels, the bar or the card.
                let inside = (x - foot.0).abs() <= half + 0.5 && area.3 <= high && area.1 >= bar;
                (!taken && inside).then_some(area)
            };
            // Below it, above it, or close under its foot: the screen in front
            // of one at the back reaches up nearly to there.
            let mut heights = vec![foot.1 + below, top.1 - 24.0, foot.1 + 1.0];
            // Behind the card, its name stands over the card.
            if overlaps(screens[at + 1], card) {
                heights.extend([card.1 - 22.0, card.1 - 44.0]);
            }
            let mut spots: Vec<Option<Area>> = heights.iter().map(|&y| clear(middle, y)).collect();
            // On a crowded plate: higher up, or off to a side as far as it
            // still reaches its computer.
            for y in [top.1 - 44.0, screens[0].1 - 21.0] {
                heights.push(y);
                spots.push(clear(middle, y));
            }
            for x in [foot.0 - half, foot.0 + half] {
                let x = x.max(left + half).min(wide - half);
                spots.extend(heights.iter().map(|&y| clear(x, y)));
            }
            // How much of it would lie over another computer's screen.
            let over = |area: Area| {
                let others = screens.iter().enumerate().filter(|(of, _)| *of != at + 1);
                others.map(|(_, &screen)| share(area, screen)).fold(0.0, f32::max)
            };
            // Off this computer's screen before any other, and of those with
            // the least, the first: on a crowded plate some of it may have to
            // lie over one, which is better than no name.
            let spot = spots.iter().flatten().copied().min_by(|a, b| {
                share(*a, screens[0]).total_cmp(&share(*b, screens[0])).then(over(*a).total_cmp(&over(*b)))
            });
            if let Some(area) = spot {
                names.push(area);
            }
            frame.tags.push(Tag {
                id: mover.body.id.clone(),
                name: mover.body.name.clone().into(),
                online: mover.body.online,
                chosen,
                x: foot.0 - width / 2.0,
                y: top.1,
                width,
                height,
                label: spot.map_or(0.0, |a| a.1 - top.1),
                aside: spot.map_or(0.0, |a| (a.0 + a.2) / 2.0 - foot.0),
                named: spot.is_some() && !mover.leaving,
            });
        }
        // Keyboard order: ring by ring, round each.
        frame.tags.sort_by(|a, b| a.id.cmp(&b.id));
        frame
    }
}

/// Left, top, right and bottom.
type Area = (f32, f32, f32, f32);

fn overlaps(a: Area, b: Area) -> bool {
    a.0 < b.2 && a.2 > b.0 && a.1 < b.3 && a.3 > b.1
}

/// How much of `a` lies under `over`, from 0 to 1.
fn share(a: Area, over: Area) -> f32 {
    let across = (a.2.min(over.2) - a.0.max(over.0)).max(0.0);
    let down = (a.3.min(over.3) - a.1.max(over.1)).max(0.0);
    across * down / ((a.2 - a.0) * (a.3 - a.1))
}

/// Where the screen standing at `x`, `z` is drawn, held `lift` off the plate.
fn screen(camera: &Camera, x: f32, lift: f32, z: f32, size: f32) -> Area {
    let foot = camera.project(x, lift, z);
    let half = 0.51 * size * foot.2;
    (foot.0 - half, camera.project(x, lift + 0.95 * size, z).1, foot.0 + half, foot.1)
}

/// This computer's: on the coral stand, which is 0.2 high (scene.wgsl).
fn own_screen(camera: &Camera) -> Area {
    screen(camera, 0.0, 0.2, 0.0, 1.18)
}

/// The computer on the plate `by` places round from `chosen`: ring by ring,
/// round each.
fn neighbour(bodies: &[Body], chosen: Option<&str>, by: isize) -> Option<String> {
    let shown = &bodies[..bodies.len().min(MOST)];
    let places = arrange(&shown.iter().map(|b| b.online).collect::<Vec<_>>());
    let mut order: Vec<(f32, f32, &str)> =
        shown.iter().zip(places).map(|(b, (ring, place))| (ring, place, b.id.as_str())).collect();
    order.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.total_cmp(&b.1)));
    let at = order.iter().position(|o| Some(o.2) == chosen).unwrap_or(0);
    let next = (at as isize + by).rem_euclid(order.len().max(1) as isize) as usize;
    order.get(next).map(|o| o.2.to_string())
}

/// The plate's one stop for the keyboard: the arrows go round the computers,
/// and `keyed` has the ring drawn on the chosen one.
pub fn keys(
    bodies: impl Fn() -> Vec<Body> + Copy + 'static,
    chosen: impl Fn() -> Option<String> + Copy + 'static,
    keyed: Signal<bool>,
    on_pick: impl Fn(String) + 'static,
) -> View {
    keyed.set(false);
    // It must stay one the pointer could reach: Windows leaves a view with
    // no pointer events out of the Tab order, though the headless runner
    // keeps it.
    view()
        .absolute()
        .w(px(1.0))
        .h(px(1.0))
        .focusable(move || !bodies().is_empty())
        // Said as a group of which one is chosen.
        .role(AccessibilityRole::Radiogroup)
        .label(move || -> SharedString {
            let (list, chosen) = (bodies(), chosen());
            let Some(body) = list.iter().find(|b| Some(&b.id) == chosen.as_ref()).or(list.first()) else {
                return SharedString::default();
            };
            said(&body.name, &body.id, body.online).into()
        })
        .on_focus(move || keyed.set(true))
        .on_blur(move || keyed.set(false))
        .on_key_down(move |e: &KeyEvent| {
            let by = match e.key.as_ref() {
                "ArrowLeft" => -1,
                "ArrowRight" => 1,
                _ => return,
            };
            if let Some(next) = neighbour(&bodies(), chosen().as_deref(), by) {
                on_pick(next);
            }
        })
}

/// Runs frames until everything is where it is going.
#[derive(Clone, Copy)]
struct Motor {
    world: Stored<World>,
    shown: Signal<Frame>,
    owner: Owner,
}

impl Motor {
    fn kick(self) {
        if self.world.with(|w| std::mem::replace(&mut w.running, true)) {
            return;
        }
        self.owner.run(|| {
            let _ = spawn(async move {
                let mut last = None;
                loop {
                    // The first picture, and every still one, is drawn at
                    // once: the frame clock stops while nobody can see the
                    // screen.
                    let first = self.world.with(|w| !std::mem::replace(&mut w.drawn, true));
                    let dt = if first || reduce_motion() || self.world.with(|w| w.still) {
                        9.0
                    } else {
                        let now = next_frame().await;
                        last.replace(now).map_or(1.0 / 60.0, |before| now.duration_since(before).as_secs_f32().min(0.05))
                    };
                    let frame = self.world.with(|w| w.step(dt));
                    let moving = frame.moving;
                    self.shown.set(frame);
                    if !moving {
                        break;
                    }
                }
                self.world.with(|w| w.running = false);
            });
        });
    }
}

/// Whether the scene can be drawn at all; Home shows the list if not.
pub fn available() -> bool {
    Shader::compile(SHADER).is_ok()
}

/// The plate with `bodies` on it, `chosen` turned to the front.
/// `covered` is what lies over it; `keyed` says the keyboard is on the plate
/// ([`keys`]).
pub fn scene(
    bodies: impl Fn() -> Vec<Body> + 'static,
    chosen: impl Fn() -> Option<String> + 'static,
    covered: impl Fn() -> Covered + 'static,
    still: impl Fn() -> bool + 'static,
    on_pick: impl Fn(String) + Copy + 'static,
    on_failed: impl Fn() + 'static,
    keyed: Signal<bool>,
) -> View {
    built(bodies, chosen, covered, still, on_pick, on_failed, Some(keyed))
}

/// The plate alone, with nothing on it to read or press: what stands behind a
/// card.
pub fn backdrop(bodies: impl Fn() -> Vec<Body> + 'static, still: impl Fn() -> bool + 'static) -> View {
    built(bodies, || None, Covered::default, still, |_| {}, || {}, None)
}

fn built(
    bodies: impl Fn() -> Vec<Body> + 'static,
    chosen: impl Fn() -> Option<String> + 'static,
    covered: impl Fn() -> Covered + 'static,
    still: impl Fn() -> bool + 'static,
    on_pick: impl Fn(String) + Copy + 'static,
    on_failed: impl Fn() + 'static,
    // None: a picture alone.
    named: Option<Signal<bool>>,
) -> View {
    let motor = Motor { world: stored(World::default()), shown: signal(Frame::default()), owner: Owner::current() };
    let size = signal((0.0f32, 0.0f32));
    // The picture takes a moment to build the first time.
    let drawn = signal(false);
    effect(move || {
        let (list, pick, view_size, over, still) = (bodies(), chosen(), size.get(), covered(), still());
        if view_size.0 <= 0.0 {
            return;
        }
        motor.world.with(|w| {
            (w.view, w.covered, w.still) = (view_size, over, still);
            w.set(list, pick);
        });
        motor.kick();
    });
    let shown = motor.shown;
    let mut root = view()
        .absolute()
        .inset_0()
        .overflow_hidden()
        .on_layout(move |b: &Bounds<Points>| size.set((b.size.width.0, b.size.height.0)))
        .on_mouse_move(move |e: &MouseEvent| {
            let x = e.page_position.x.0;
            let turned = motor.world.with(|w| {
                if e.pressed_button != Some(MouseButton::Left) {
                    w.drag = None;
                    return false;
                }
                let moved = w.drag.replace(x).map_or(0.0, |before| x - before);
                w.spin += moved * 0.005;
                w.want = w.spin;
                moved != 0.0
            });
            if turned {
                motor.kick();
            }
        })
        .on_wheel(move |e: &WheelEvent| {
            let by = match e.delta {
                WheelDelta::Lines(d) => (d.x + d.y) * 0.16,
                WheelDelta::Points(d) => (d.x.0 + d.y.0) * 0.0016,
            };
            motor.world.with(|w| w.want += by);
            motor.kick();
        })
        .on_pan_end(move |e: &PanEvent| {
            let picked = motor.world.with(|w| {
                w.drag = None;
                w.settle(e.velocity_x * 0.005)
            });
            if let Some(id) = picked {
                on_pick(id);
                motor.kick();
            }
        });
    // A picture alone takes no drag to settle.
    match Shader::compile(SHADER) {
        Ok(program) => {
            root = root.child(
                shader()
                    .absolute()
                    .inset_0()
                    .source(program)
                    .on_ready(move |_: &()| drawn.set(true))
                    .on_error(move |_: &ShaderErrorEvent| on_failed())
                    .uniform("stage", move || color(ui::theme::stage()))
                    .uniform("plate", move || color(ui::theme::plate()))
                    .uniform("coral", move || color(theme().primary))
                    .uniform("night", move || if dark() { 1.0_f32 } else { 0.0 })
                    .uniform("mid", move || shown.with(|f| f.mid))
                    .uniform("zoom", move || shown.with(|f| f.zoom))
                    .uniform("pitch", move || shown.with(|f| f.pitch))
                    .uniform("dist", move || shown.with(|f| f.distance))
                    .uniform("spin", move || shown.with(|f| f.spin))
                    .uniform("mark", move || shown.with(|f| f.mark))
                    .uniform("n", move || shown.with(|f| f.bodies.len() as i32))
                    // A coarser edge while it moves; the still picture is sharp.
                    .uniform("aa", move || shown.with(|f| if f.moving { 2 } else { 4 }))
                    .uniform("dev", move || shown.with(|f| f.bodies.iter().map(|&v| UniformValue::from(v)).collect::<Vec<_>>()))
                    .uniform("look", move || shown.with(|f| f.looks.iter().map(|&v| UniformValue::from(v)).collect::<Vec<_>>())),
            );
        }
        Err(e) => {
            tracing::warn!("the 3D scene can't be drawn: {e}");
            on_failed();
        }
    }
    let Some(keyed) = named else {
        return root;
    };
    // The names come with the picture: over an empty stage they float.
    root.child(
        view()
            .absolute()
            .inset_0()
            .opacity(move || if drawn.get() { 1.0_f32 } else { 0.0 })
            .transition_opacity()
            .eased(motion::FAST)
            .child(mine(shown))
            .child(each(
                move || shown.with(|f| f.tags.clone()),
                |tag: &Tag| tag.id.clone(),
                move |tag: ReadSignal<Tag>, _| computer(tag, keyed, on_pick),
            )),
    )
}

/// "This computer", under its stand.
fn mine(shown: Signal<Frame>) -> impl IntoElement {
    view()
        .absolute()
        .w(px(160.0))
        .items_center()
        .left(move || px(shown.with(|f| f.mine.map_or(0.0, |m| m.0)) - 80.0))
        .top(move || px(shown.with(|f| f.mine.map_or(0.0, |m| m.1))))
        .opacity(move || if shown.with(|f| f.mine.is_some()) { 1.0_f32 } else { 0.0 })
        .child(
            text(|| t!("home.yourDesktop"))
                .text_size(px(13.0))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(ui::theme::stage_foreground),
        )
}

/// One computer's press area and name. Presses only: the keyboard has one
/// stop for all of them ([`keys`]).
fn computer(tag: ReadSignal<Tag>, keyed: Signal<bool>, on_pick: impl Fn(String) + 'static) -> impl IntoElement {
    button()
        .focusable(false)
        .on_press(move || on_pick(tag.with_untracked(|t| t.id.clone())))
        .cursor_pointer()
        .accessibility_label(move || {
            let t = tag.get();
            Some(said(&t.name, &t.id, t.online).into())
        })
        .absolute()
        .left(move || px(tag.with(|t| t.x)))
        .top(move || px(tag.with(|t| t.y)))
        .w(move || px(tag.with(|t| t.width)))
        .h(move || px(tag.with(|t| t.height)))
        .rounded(px(radius::CONTROL))
        .style_when(
            move || keyed.get() && tag.with(|t| t.chosen),
            |s| s.outline(px(3.0)).outline_color(move || theme().ring),
        )
        .child(
            view()
                .absolute()
                .left(move || px(tag.with(|t| t.width / 2.0 + t.aside) - 90.0))
                .top(move || px(tag.with(|t| t.label)))
                .w(px(180.0))
                .items_center()
                .opacity(move || if tag.with(|t| t.named) { 1.0_f32 } else { 0.0 })
                .transition_opacity()
                .eased(motion::FAST)
                .child(
                    text(move || tag.with(|t| t.name.clone()))
                        .text_size(px(14.0))
                        .font_weight(FontWeight::SEMIBOLD)
                        .truncate()
                        .text_color(ui::theme::stage_foreground),
                ),
        )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_scene_compiles() {
        Shader::compile(SHADER).unwrap();
    }

    /// Home at 880 by 560, 1120 by 720 and 1600 by 900: the plate's size and
    /// what lies over it.
    const WINDOWS: [((f32, f32), Covered); 3] = [
        ((804.0, 560.0), Covered { left: 300.0, top: 130.0, corner: (272.0, 290.0) }),
        ((1044.0, 720.0), Covered { left: 330.0, top: 126.0, corner: (382.0, 365.0) }),
        ((1524.0, 900.0), Covered { left: 330.0, top: 76.0, corner: (382.0, 365.0) }),
    ];

    /// The plate at rest with `online` computers on it and the `chosen`th in front.
    fn settled(online: &[bool], chosen: usize, view: (f32, f32), covered: Covered) -> (Frame, Camera) {
        let mut world = World { view, covered, ..World::default() };
        let bodies = online
            .iter()
            .enumerate()
            .map(|(i, &online)| Body { id: format!("{i}"), name: format!("DESKTOP-{i}"), online, open: false })
            .collect();
        world.set(bodies, Some(format!("{chosen}")));
        let frame = (0..3).map(|_| world.step(9.0)).last().unwrap();
        (frame, world.camera.unwrap())
    }

    fn name_area(tag: &Tag) -> Area {
        let middle = tag.x + tag.width / 2.0 + tag.aside;
        let half = tag.name.chars().count().min(24) as f32 * 4.0 + 8.0;
        (middle - half, tag.y + tag.label, middle + half, tag.y + tag.label + 20.0)
    }

    /// A name that would lie over the screen of another goes elsewhere: seven
    /// computers, one of them away, in the window the pictures are taken in.
    #[test]
    fn names_keep_off_the_other_screens() {
        let (view, covered) = WINDOWS[1];
        let online = [true, true, true, true, true, true, false];
        let (frame, camera) = settled(&online, 0, view, covered);
        let drawn = |t: &Tag| (t.x, t.y, t.x + t.width, t.y + t.height);
        let mut screens = vec![("this computer", own_screen(&camera))];
        screens.extend(frame.tags.iter().map(|t| (t.id.as_str(), drawn(t))));
        for tag in frame.tags.iter().filter(|t| t.named) {
            for &(other, screen) in &screens {
                assert!(other == tag.id || share(name_area(tag), screen) <= 0.25, "{} over {other}", tag.id);
            }
        }
    }

    /// This computer stands on the coral stand, which the shader draws 0.2
    /// high: a crowded plate's names keep off its screen where it is drawn.
    #[test]
    fn no_name_lies_over_this_computer_s_screen_on_its_stand() {
        for (view, covered) in WINDOWS {
            for count in 7..=8_usize {
                for chosen in 0..count {
                    let (frame, camera) = settled(&vec![true; count], chosen, view, covered);
                    let (left, _, right, _) = own_screen(&camera);
                    let mine = (left, camera.project(0.0, 0.2 + 0.95 * 1.18, 0.0).1, right, camera.project(0.0, 0.2, 0.0).1);
                    for tag in frame.tags.iter().filter(|t| t.named) {
                        let over = share(name_area(tag), mine);
                        assert!(over == 0.0, "{view:?} {count} computers, {chosen} in front: {over} of {} over it", tag.name);
                    }
                }
            }
        }
    }

    /// One to five computers: each is seen, or at least its name is, whichever
    /// is in front.
    #[test]
    fn every_computer_is_seen_beside_the_card() {
        for (view, covered) in WINDOWS {
            let card = (view.0 - covered.corner.0, view.1 - covered.corner.1, view.0, view.1);
            for count in 1..=5_usize {
                // Offline ones stand further out.
                for away in 0..=1_usize.min(count - 1) {
                    let online: Vec<bool> = (0..count).map(|i| i + away < count).collect();
                    for chosen in 0..count {
                        let (frame, camera) = settled(&online, chosen, view, covered);
                        let mine = own_screen(&camera);
                        let panels = (0.0, 0.0, covered.left, view.1);
                        for tag in &frame.tags {
                            let at = format!("{view:?} {count} computers, {away} away, {chosen} in front: {}", tag.name);
                            let drawn = (tag.x, tag.y, tag.x + tag.width, tag.y + tag.height);
                            let name = name_area(tag);
                            assert!(tag.named, "no name at {at}");
                            assert!(share(name, card) == 0.0 && name.0 >= covered.left && name.1 >= covered.top, "name covered at {at}");
                            assert!(share(name, mine) == 0.0, "name over this computer's screen at {at}");
                            let others = frame.tags.iter().filter(|t| t.id != tag.id);
                            let worst = others.map(|t| share(name, (t.x, t.y, t.x + t.width, t.y + t.height))).fold(0.0, f32::max);
                            assert!(worst <= 0.25, "name over another screen at {at}");
                            assert!(share(drawn, panels) < 0.2, "under the panels at {at}");
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn online_computers_alternate_rings_and_offline_ones_stand_outside() {
        let rings = |online: &[bool]| arrange(online).into_iter().map(|p| p.0).collect::<Vec<_>>();
        assert_eq!(
            rings(&[true, false, true, true, true, true]),
            [RINGS[0], RINGS[2], RINGS[1], RINGS[0], RINGS[1], RINGS[0]]
        );
        // A few stay together, close in.
        assert_eq!(rings(&[true, false, true]), [RINGS[0]; 3]);
    }

    #[test]
    fn the_plate_turns_the_short_way() {
        assert!((turn_to(0.1, TAU - 0.1) + 0.2).abs() < 1e-5);
        assert!((turn_to(TAU - 0.1, 0.1) - 0.2).abs() < 1e-5);
    }

    fn body(id: &str) -> Body {
        Body { id: id.into(), name: id.into(), online: true, open: false }
    }

    fn rest(world: &mut World) -> Frame {
        let mut frame = world.step(1.0 / 60.0);
        for _ in 0..600 {
            frame = world.step(1.0 / 60.0);
        }
        frame
    }

    #[test]
    fn a_drag_let_go_settles_in_front_of_the_nearest_computer() {
        let mut world = World { view: (1000.0, 700.0), ..Default::default() };
        world.set(vec![body("1"), body("2"), body("3")], Some("1".into()));
        rest(&mut world);
        // Dragged until "2" is nearly, but not quite, in front.
        let place = |world: &World, id: &str| world.movers.iter().find(|m| m.body.id == id).unwrap().place;
        world.spin = -place(&world, "2") - FRONT + 0.3;
        world.want = world.spin;
        assert_eq!(world.settle(0.0).as_deref(), Some("2"));
        rest(&mut world);
        assert!(turn_to(world.spin + place(&world, "2"), -FRONT).abs() < 0.01);
        assert_eq!(world.chosen.as_deref(), Some("2"));
    }

    #[test]
    fn no_name_lies_under_the_panels() {
        let mut world = World { view: (800.0, 600.0), covered: Covered { left: 330.0, ..Default::default() }, ..Default::default() };
        let names: Vec<Body> = (0..12).map(|i| body(&format!("a long computer name {i}"))).collect();
        world.set(names, None);
        for spin in 0..16 {
            world.spin = spin as f32 * TAU / 16.0;
            world.want = world.spin;
            for tag in rest(&mut world).tags.iter().filter(|t| t.named) {
                assert!(name_area(tag).0 >= 329.9, "{} at {spin}", tag.name);
            }
        }
    }

    #[test]
    fn the_arrows_go_round_the_plate() {
        let list = [body("1"), body("2"), body("3")];
        assert_eq!(neighbour(&list, Some("1"), 1).as_deref(), Some("2"));
        assert_eq!(neighbour(&list, Some("3"), 1).as_deref(), Some("1"));
        assert_eq!(neighbour(&list, Some("1"), -1).as_deref(), Some("3"));
        // Of more, "1", "3" and "5" are on the inner ring, "2", "4" and "6" on
        // the next.
        let list = ["1", "2", "3", "4", "5", "6"].map(body);
        assert_eq!(neighbour(&list, Some("1"), 1).as_deref(), Some("3"));
        assert_eq!(neighbour(&list, Some("5"), 1).as_deref(), Some("2"));
        assert_eq!(neighbour(&list, Some("1"), -1).as_deref(), Some("6"));
    }

    #[test]
    fn a_world_comes_to_rest() {
        let mut world = World { view: (1000.0, 700.0), ..Default::default() };
        world.set(vec![body("1"), body("2")], Some("2".into()));
        let mut frame = world.step(1.0 / 60.0);
        for _ in 0..600 {
            if !frame.moving {
                break;
            }
            frame = world.step(1.0 / 60.0);
        }
        assert!(!frame.moving);
        assert_eq!(frame.bodies.len(), 3);
        // The chosen one faces the front.
        assert!(frame.mark[1] > 0.0);
        world.set(vec![body("2")], Some("2".into()));
        for _ in 0..600 {
            frame = world.step(1.0 / 60.0);
        }
        assert_eq!(frame.bodies.len(), 2);
    }
}
