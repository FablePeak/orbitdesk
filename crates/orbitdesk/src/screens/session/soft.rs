//! A screen drawn by the processor, for a computer without a graphics card
//! (see [`crate::graphics::Graphics::by_processor`]): only the part in sight, at the size it is seen, into an ordinary
//! image. A new picture is made when the last one is up, and no sooner than
//! [`EVERY`], so a slow computer drops pictures rather than falling behind.

use std::sync::Arc;
use std::time::{Duration, Instant};

use nsh_core::element::{ImageSrc, pixel_ratio};
use nsh_core::prelude::*;

use super::picture::Picture;
use crate::core::CoreRef;
use crate::screens::job::Jobs;

/// The most pictures a second is one every this long.
const EVERY: Duration = Duration::from_millis(66);

/// An image that never says it is up counts as up after this long.
const UP_WITHIN: Duration = Duration::from_millis(500);

/// The part of a screen to show, where, and at what size.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Cut {
    /// Left, top, width and height in the view, in points.
    pub at: [f32; 4],
    /// The pixels of the screen shown there: left, top, width and height.
    pub from: [usize; 4],
    /// The size to make them.
    pub size: (usize, usize),
}

/// What of a `screen` placed at `place` (in points) is in a view of `room`.
pub fn cut(place: [f32; 4], room: (f32, f32), screen: (usize, usize), density: f32) -> Option<Cut> {
    let [x, y, w, h] = place;
    if screen.0 == 0 || screen.1 == 0 || w <= 0.0 || h <= 0.0 || room.0 <= 0.0 || room.1 <= 0.0 {
        return None;
    }
    // One way: where the part starts and how long it is in the view, its
    // first pixel and how many, and how many to make of them.
    let along = |start: f32, length: f32, room: f32, pixels: usize| {
        let per = length / pixels as f32;
        let first = ((-start / per).floor().max(0.0) as usize).min(pixels);
        let last = (((room - start) / per).ceil().max(0.0) as usize).min(pixels);
        (last > first).then(|| {
            let count = last - first;
            let seen = count as f32 * per;
            // Never more than there are: the image stretches for less.
            let made = ((seen * density).round() as usize).clamp(1, count);
            (start + first as f32 * per, seen, first, count, made)
        })
    };
    let (left, width, first_x, count_x, made_x) = along(x, w, room.0, screen.0)?;
    let (top, height, first_y, count_y, made_y) = along(y, h, room.1, screen.1)?;
    Some(Cut { at: [left, top, width, height], from: [first_x, first_y, count_x, count_y], size: (made_x, made_y) })
}

/// The pixels `from` of an RGBA screen `width` wide, at `size` (no larger):
/// each one the mean of those it stands for.
pub fn scaled(rgba: &[u8], width: usize, from: [usize; 4], size: (usize, usize)) -> Vec<u8> {
    let [x, y, w, h] = from;
    let (tw, th) = size;
    let mut out = vec![0; tw * th * 4];
    if size == (w, h) {
        for (row, to) in out.chunks_exact_mut(w * 4).enumerate() {
            let at = ((y + row) * width + x) * 4;
            to.copy_from_slice(&rgba[at..at + w * 4]);
        }
        return out;
    }
    let span = |i: usize, whole: usize, parts: usize| {
        let first = i * whole / parts;
        (first, ((i + 1) * whole / parts).max(first + 1))
    };
    let columns: Vec<(usize, usize)> = (0..tw).map(|i| span(i, w, tw)).collect();
    let mut sums = vec![[0_u32; 3]; tw];
    for (j, to) in out.chunks_exact_mut(tw * 4).enumerate() {
        let (top, bottom) = span(j, h, th);
        sums.fill([0; 3]);
        for row in top..bottom {
            let line = &rgba[((y + row) * width + x) * 4..][..w * 4];
            for (sum, &(first, end)) in sums.iter_mut().zip(&columns) {
                for pixel in line[first * 4..end * 4].chunks_exact(4) {
                    for (s, &v) in sum.iter_mut().zip(pixel) {
                        *s += u32::from(v);
                    }
                }
            }
        }
        for ((pixel, sum), &(first, end)) in to.chunks_exact_mut(4).zip(&sums).zip(&columns) {
            let of = ((end - first) * (bottom - top)) as u32;
            pixel.copy_from_slice(&[(sum[0] / of) as u8, (sum[1] / of) as u8, (sum[2] / of) as u8, 255]);
        }
    }
    out
}

#[derive(Clone, Copy, PartialEq)]
enum Making {
    Nothing,
    /// The pixels, on another thread.
    Pixels,
    /// The image in this layer, since when.
    Image(usize, Instant),
}

struct Drawing {
    making: Making,
    /// The picture and the cut last made.
    made: Option<(u64, Cut)>,
}

/// Draws `picture` placed at `place()` (points) in a view of `room()`;
/// `on_drawn` hears each time one is up.
pub fn screen(
    picture: Arc<Picture>,
    core: CoreRef,
    place: impl Fn() -> [f32; 4] + 'static,
    room: impl Fn() -> (f32, f32) + 'static,
    on_drawn: impl Fn() + Copy + 'static,
) -> View {
    // Two images, one over the other: an image shows nothing while it loads a
    // new source, so each new picture goes into the one not in sight.
    let blank = || ImageSrc::rgba(1, 1, [0_u8, 0, 0, 0]);
    let layers = [signal((blank(), [0.0_f32; 4])), signal((blank(), [0.0_f32; 4]))];
    let front = signal(0_usize);
    let drawing = stored(Drawing { making: Making::Nothing, made: None });
    let density = computed(pixel_ratio);
    let jobs = Jobs::new();
    let up = move |layer: usize| {
        let was = drawing.with(|d| match d.making {
            Making::Image(l, _) if l == layer => {
                d.making = Making::Nothing;
                true
            }
            _ => false,
        });
        if was {
            front.set(layer);
            on_drawn();
        }
    };
    let _ = set_interval(EVERY, move || {
        match drawing.with(|d| d.making) {
            Making::Nothing => {}
            Making::Pixels => return,
            Making::Image(layer, since) => {
                if since.elapsed() > UP_WITHIN {
                    up(layer);
                }
                return;
            }
        }
        let Some(cut) = cut(place(), room(), picture.size(), density.get_untracked()) else { return };
        let version = picture.version();
        if drawing.with(|d| d.made == Some((version, cut))) {
            return;
        }
        drawing.with(|d| (d.making, d.made) = (Making::Pixels, Some((version, cut))));
        let from = picture.clone();
        jobs.run(
            &core,
            async move { tokio::task::spawn_blocking(move || from.cut_out(&cut)).await.ok().flatten() },
            move |pixels| {
                let Some(pixels) = pixels.flatten() else {
                    // The screen changed size meanwhile: the next one.
                    drawing.with(|d| (d.making, d.made) = (Making::Nothing, None));
                    return;
                };
                let layer = 1 - front.get_untracked();
                drawing.with(|d| d.making = Making::Image(layer, Instant::now()));
                layers[layer].set((ImageSrc::rgba(cut.size.0 as u32, cut.size.1 as u32, pixels), cut.at));
            },
        );
    });
    let one = move |i: usize| {
        let at = move |n: usize| px(layers[i].with(|l| l.1[n]));
        image(move || layers[i].with(|l| l.0.clone()))
            .test_id(if i == 0 { "soft-below" } else { "soft-above" })
            .object_fit(ResizeMode::Stretch)
            .on_load_end(move |_: &()| up(i))
            .absolute()
            .left(move || at(0))
            .top(move || at(1))
            .w(move || at(2))
            .h(move || at(3))
    };
    view()
        .test_id("soft-picture")
        .absolute()
        .inset_0()
        .overflow_hidden()
        .pointer_events(PointerEvents::None)
        .child(one(0))
        // The one above shows itself only while it has the newest picture.
        .child(one(1).opacity(move || if front.get() == 1 { 1.0_f32 } else { 0.0 }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_what_is_in_sight_is_made_and_at_the_size_it_is_seen() {
        // A screen fitted with bars above and below, at half its size.
        let whole = cut([0.0, 20.0, 960.0, 540.0], (960.0, 580.0), (1920, 1080), 1.0).unwrap();
        assert_eq!((whole.at, whole.from, whole.size), ([0.0, 20.0, 960.0, 540.0], [0, 0, 1920, 1080], (960, 540)));
        // A denser display gets more of them, but never more than there are.
        assert_eq!(cut([0.0, 0.0, 960.0, 540.0], (960.0, 540.0), (1920, 1080), 1.5).unwrap().size, (1440, 810));
        assert_eq!(cut([0.0, 0.0, 400.0, 300.0], (400.0, 300.0), (40, 30), 2.0).unwrap().size, (40, 30));
        // At its own size and scrolled: what the window has room for.
        let part = cut([-100.0, -50.0, 1920.0, 1080.0], (800.0, 600.0), (1920, 1080), 1.0).unwrap();
        assert_eq!((part.at, part.from, part.size), ([0.0, 0.0, 800.0, 600.0], [100, 50, 800, 600], (800, 600)));
        // Scrolled between two pixels, the part covers both.
        let between = cut([-0.5, 0.0, 20.0, 10.0], (10.0, 10.0), (10, 5), 1.0).unwrap();
        assert_eq!((between.at, between.from), ([-0.5, 0.0, 12.0, 10.0], [0, 0, 6, 5]));
        assert_eq!(cut([900.0, 0.0, 100.0, 100.0], (800.0, 600.0), (100, 100), 1.0), None);
        assert_eq!(cut([0.0, 0.0, 100.0, 100.0], (800.0, 600.0), (0, 0), 1.0), None);
    }

    #[test]
    fn pixels_are_cut_out_and_shrunk_to_their_mean() {
        // 4 x 2, each pixel named by its place.
        let screen: Vec<u8> = (0..8_u8).flat_map(|i| [i * 10, i, 0, 255]).collect();
        assert_eq!(scaled(&screen, 4, [1, 0, 2, 2], (2, 2)), [
            10, 1, 0, 255, 20, 2, 0, 255, //
            50, 5, 0, 255, 60, 6, 0, 255,
        ]);
        // Each half of the screen as one pixel: of 0, 1, 4, 5 and 2, 3, 6, 7.
        assert_eq!(scaled(&screen, 4, [0, 0, 4, 2], (2, 1)), [25, 2, 0, 255, 45, 4, 0, 255]);
    }
}
