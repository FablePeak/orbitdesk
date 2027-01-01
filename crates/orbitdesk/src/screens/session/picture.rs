//! The other computer's screen: its pixels, the wgpu renderer that shows them
//! and the arithmetic of where they go. `image()` would be simpler, but it is
//! blank much of the time on Windows (longbridge/nsh#9364).

use std::collections::VecDeque;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use nsh_gpu::{GpuContext, GpuFrame, GpuRenderer, GpuWaker, wgpu};

use super::soft::{Cut, scaled};
use crate::config::ViewStyle;
use crate::controller::Patch;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Area {
    x: usize,
    y: usize,
    w: usize,
    h: usize,
}

/// How many changed rectangles are remembered; a renderer further behind
/// than that uploads everything again.
const LOG: usize = 256;

#[derive(Default)]
struct Pixels {
    size: (usize, usize),
    /// Opaque RGBA.
    rgba: Vec<u8>,
    version: u64,
    log: VecDeque<(u64, Area)>,
    /// Renderers that saw less than this need everything.
    whole_since: u64,
}

impl Pixels {
    fn resize(&mut self, size: (usize, usize)) {
        self.size = size;
        self.rgba = vec![0; size.0 * size.1 * 4];
        for pixel in self.rgba.chunks_exact_mut(4) {
            pixel[3] = 255;
        }
        self.version += 1;
        self.whole_since = self.version;
        self.log.clear();
    }

    /// What changed since version `seen`: `None` is all of it.
    fn since(&self, seen: u64) -> Option<Vec<Area>> {
        if seen < self.whole_since {
            return None;
        }
        Some(self.log.iter().filter(|(v, _)| *v > seen).map(|(_, a)| *a).collect())
    }
}

/// The pixels of one session, shared with every view that shows them.
#[derive(Default)]
pub struct Picture {
    pixels: Mutex<Pixels>,
    wakers: Mutex<Vec<GpuWaker>>,
}

impl Picture {
    /// Copies the changed rectangles of a `size` screen in.
    pub fn paint(&self, size: (usize, usize), patches: &[Patch]) {
        {
            let mut p = self.pixels.lock().unwrap();
            if p.size != size {
                p.resize(size);
            }
            p.version += 1;
            let version = p.version;
            let (w, h) = size;
            for patch in patches {
                if patch.x + patch.w > w || patch.y + patch.h > h || patch.rgba.len() < patch.w * patch.h * 4 {
                    continue;
                }
                for row in 0..patch.h {
                    let from = &patch.rgba[row * patch.w * 4..(row + 1) * patch.w * 4];
                    let at = ((patch.y + row) * w + patch.x) * 4;
                    let to = &mut p.rgba[at..at + patch.w * 4];
                    to.copy_from_slice(from);
                    // The decoder leaves alpha as it finds it.
                    for pixel in to.chunks_exact_mut(4) {
                        pixel[3] = 255;
                    }
                }
                p.log.push_back((version, Area { x: patch.x, y: patch.y, w: patch.w, h: patch.h }));
            }
            while p.log.len() > LOG {
                if let Some((version, _)) = p.log.pop_front() {
                    p.whole_since = version;
                }
            }
        }
        self.wake();
    }

    /// Forgets the screen (and frees it).
    pub fn clear(&self) {
        self.pixels.lock().unwrap().resize((0, 0));
        self.wake();
    }

    /// Whether there is a screen to show.
    pub fn has_picture(&self) -> bool {
        let size = self.size();
        size.0 > 0 && size.1 > 0
    }

    pub fn size(&self) -> (usize, usize) {
        self.pixels.lock().unwrap().size
    }

    /// Goes up with every change.
    pub fn version(&self) -> u64 {
        self.pixels.lock().unwrap().version
    }

    /// The pixels of `cut`, at its size; `None` if the screen is no longer
    /// large enough to have them.
    pub fn cut_out(&self, cut: &Cut) -> Option<Vec<u8>> {
        let p = self.pixels.lock().unwrap();
        let [x, y, w, h] = cut.from;
        (x + w <= p.size.0 && y + h <= p.size.1).then(|| scaled(&p.rgba, p.size.0, cut.from, cut.size))
    }

    /// The screen as it is now, for a screenshot.
    pub fn snapshot(&self) -> Option<(usize, usize, Vec<u8>)> {
        let p = self.pixels.lock().unwrap();
        (p.size.0 > 0 && p.size.1 > 0).then(|| (p.size.0, p.size.1, p.rgba.clone()))
    }

    pub fn wake(&self) {
        for waker in self.wakers.lock().unwrap().iter() {
            waker.wake();
        }
    }

    fn register(&self, waker: GpuWaker) {
        let mut wakers = self.wakers.lock().unwrap();
        // A replaced renderer's waker does nothing; keep the newest few.
        let extra = wakers.len().saturating_sub(7);
        wakers.drain(..extra);
        wakers.push(waker);
    }
}

/// Where a view draws the screen, as fractions of the view: left, top, width
/// and height. A part outside the view is cut off.
pub type Placement = Arc<Mutex<[f32; 4]>>;

const SHADER: &str = r#"
@group(0) @binding(0) var screen: texture_2d<f32>;
@group(0) @binding(1) var smooth_sampler: sampler;
@group(0) @binding(2) var<uniform> place: vec4<f32>;

struct Out { @builtin(position) position: vec4<f32>, @location(0) uv: vec2<f32> };

@vertex fn vs(@builtin(vertex_index) i: u32) -> Out {
    var corners = array<vec2<f32>, 6>(
        vec2<f32>(0.0, 0.0), vec2<f32>(1.0, 0.0), vec2<f32>(0.0, 1.0),
        vec2<f32>(0.0, 1.0), vec2<f32>(1.0, 0.0), vec2<f32>(1.0, 1.0));
    let uv = corners[i];
    let p = place.xy + uv * place.zw;
    var out: Out;
    out.position = vec4<f32>(p.x * 2.0 - 1.0, 1.0 - p.y * 2.0, 0.0, 1.0);
    out.uv = uv;
    return out;
}

@fragment fn fs(o: Out) -> @location(0) vec4<f32> {
    return vec4<f32>(textureSample(screen, smooth_sampler, o.uv).rgb, 1.0);
}
"#;

struct Uploaded {
    size: (usize, usize),
    texture: wgpu::Texture,
    bind: wgpu::BindGroup,
    place: wgpu::Buffer,
}

/// Draws one session's picture into one view.
pub struct Renderer {
    picture: Arc<Picture>,
    place: Placement,
    pipeline: Option<(wgpu::TextureFormat, wgpu::RenderPipeline)>,
    uploaded: Option<Uploaded>,
    seen: u64,
    /// It has said that the picture is drawn.
    told: bool,
    /// The picture's version as last drawn, for whoever checks that it is.
    drawn: Arc<AtomicU64>,
}

impl Renderer {
    pub fn new(picture: Arc<Picture>, place: Placement) -> Self {
        Renderer { picture, place, pipeline: None, uploaded: None, seen: 0, told: false, drawn: Arc::default() }
    }

    /// Writes the version it draws into `drawn`.
    pub fn counting(mut self, drawn: Arc<AtomicU64>) -> Self {
        self.drawn = drawn;
        self
    }

    fn pipeline(device: &wgpu::Device, format: wgpu::TextureFormat) -> wgpu::RenderPipeline {
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("remote screen"),
            source: wgpu::ShaderSource::Wgsl(SHADER.into()),
        });
        device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("remote screen"),
            layout: None,
            vertex: wgpu::VertexState { module: &module, entry_point: Some("vs"), compilation_options: Default::default(), buffers: &[] },
            primitive: Default::default(),
            depth_stencil: None,
            multisample: Default::default(),
            fragment: Some(wgpu::FragmentState {
                module: &module,
                entry_point: Some("fs"),
                compilation_options: Default::default(),
                targets: &[Some(format.into())],
            }),
            multiview_mask: None,
            cache: None,
        })
    }

    /// Brings the texture up to the picture.
    fn upload(&mut self, device: &wgpu::Device, queue: &wgpu::Queue) {
        let Some((format, pipeline)) = self.pipeline.as_ref() else { return };
        let p = self.picture.pixels.lock().unwrap();
        let (w, h) = p.size;
        if w == 0 || h == 0 {
            self.uploaded = None;
            return;
        }
        let mut changed = p.since(self.seen);
        if self.uploaded.as_ref().is_none_or(|u| u.size != p.size) {
            let texture = device.create_texture(&wgpu::TextureDescriptor {
                label: Some("remote screen"),
                size: wgpu::Extent3d { width: w as u32, height: h as u32, depth_or_array_layers: 1 },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                // The pixels are sRGB: an sRGB target encodes what an sRGB
                // texture decodes, and a plain one takes them as they are.
                format: if format.is_srgb() { wgpu::TextureFormat::Rgba8UnormSrgb } else { wgpu::TextureFormat::Rgba8Unorm },
                usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
                view_formats: &[],
            });
            let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
                mag_filter: wgpu::FilterMode::Linear,
                min_filter: wgpu::FilterMode::Linear,
                ..Default::default()
            });
            let place = device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("remote screen place"),
                size: 16,
                usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            });
            let view = texture.create_view(&Default::default());
            let bind = device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("remote screen"),
                layout: &pipeline.get_bind_group_layout(0),
                entries: &[
                    wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(&view) },
                    wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::Sampler(&sampler) },
                    wgpu::BindGroupEntry { binding: 2, resource: place.as_entire_binding() },
                ],
            });
            self.uploaded = Some(Uploaded { size: p.size, texture, bind, place });
            changed = None;
        }
        let Some(uploaded) = self.uploaded.as_ref() else { return };
        let whole = [Area { x: 0, y: 0, w, h }];
        for area in changed.as_deref().unwrap_or(&whole) {
            queue.write_texture(
                wgpu::TexelCopyTextureInfo {
                    texture: &uploaded.texture,
                    mip_level: 0,
                    origin: wgpu::Origin3d { x: area.x as u32, y: area.y as u32, z: 0 },
                    aspect: wgpu::TextureAspect::All,
                },
                &p.rgba,
                wgpu::TexelCopyBufferLayout { offset: ((area.y * w + area.x) * 4) as u64, bytes_per_row: Some(w as u32 * 4), rows_per_image: None },
                wgpu::Extent3d { width: area.w as u32, height: area.h as u32, depth_or_array_layers: 1 },
            );
        }
        self.seen = p.version;
    }
}

impl GpuRenderer for Renderer {
    fn prepare(&mut self, cx: &GpuContext<'_>) {
        self.picture.register(cx.waker());
    }

    fn render(&mut self, frame: &mut GpuFrame<'_>) {
        let (device, queue) = (frame.device().clone(), frame.queue().clone());
        if self.pipeline.as_ref().is_none_or(|(f, _)| *f != frame.format()) {
            self.pipeline = Some((frame.format(), Self::pipeline(&device, frame.format())));
            self.uploaded = None;
        }
        self.upload(&device, &queue);
        // On whole pixels, so a screen shown at its own size stays sharp.
        let (width, height) = (frame.width().max(1) as f32, frame.height().max(1) as f32);
        let [x, y, w, h] = *self.place.lock().unwrap();
        let snapped = [
            (x * width).round() / width,
            (y * height).round() / height,
            (w * width).round() / width,
            (h * height).round() / height,
        ];
        if let Some(uploaded) = self.uploaded.as_ref() {
            let bytes: Vec<u8> = snapped.iter().flat_map(|v| v.to_le_bytes()).collect();
            queue.write_buffer(&uploaded.place, 0, &bytes);
        }
        let target = frame.target().clone();
        let mut pass = frame.encoder().begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("remote screen"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: &target,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color::BLACK), store: wgpu::StoreOp::Store },
            })],
            depth_stencil_attachment: None,
            timestamp_writes: None,
            occlusion_query_set: None,
            multiview_mask: None,
        });
        let mut shown = false;
        if let (Some((_, pipeline)), Some(uploaded)) = (self.pipeline.as_ref(), self.uploaded.as_ref()) {
            pass.set_pipeline(pipeline);
            pass.set_bind_group(0, &uploaded.bind, &[]);
            pass.draw(0..6, 0..1);
            shown = w > 0.0 && h > 0.0;
        }
        drop(pass);
        self.drawn.store(self.seen, Ordering::Relaxed);
        // Said once, for whoever waits to see it.
        if shown && !self.told {
            self.told = true;
            frame.emit("drawn", Default::default());
        }
    }
}

/// Where the screen lands in a view, in the view's points.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Fit {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    /// View points per remote pixel.
    pub scale: f32,
}

impl Fit {
    /// The remote pixel under a point of the view, if the screen is there.
    pub fn remote(&self, x: f32, y: f32) -> Option<(i32, i32)> {
        if self.scale <= 0.0 || x < self.x || y < self.y || x >= self.x + self.w || y >= self.y + self.h {
            return None;
        }
        Some((((x - self.x) / self.scale).floor() as i32, ((y - self.y) / self.scale).floor() as i32))
    }

    /// The view's point of a remote pixel.
    pub fn local(&self, x: i32, y: i32) -> (f32, f32) {
        (self.x + x as f32 * self.scale, self.y + y as f32 * self.scale)
    }
}

/// Fits a screen of `image` pixels into `area` points on a display of `ratio`
/// pixels per point. Larger than the area (original size, a custom scale), it
/// shows the part at `focus`, fractions across and down.
pub fn fit(area: (f32, f32), image: (usize, usize), style: ViewStyle, custom: f32, ratio: f32, focus: (f32, f32)) -> Fit {
    if image.0 == 0 || image.1 == 0 || area.0 <= 0.0 || area.1 <= 0.0 {
        return Fit::default();
    }
    let (w, h) = (image.0 as f32, image.1 as f32);
    let fill = (area.0 / w).min(area.1 / h);
    let one = 1.0 / ratio.max(0.1);
    let scale = match style {
        ViewStyle::Stretch => fill,
        ViewStyle::Shrink => fill.min(one),
        ViewStyle::Original => one,
        ViewStyle::Custom => one * custom,
    };
    let (dw, dh) = (w * scale, h * scale);
    let place = |len: f32, room: f32, at: f32| if len <= room { (room - len) / 2.0 } else { -(len - room) * at.clamp(0.0, 1.0) };
    Fit { x: place(dw, area.0, focus.0), y: place(dh, area.1, focus.1), w: dw, h: dh, scale }
}

/// Scroll bar thickness.
pub const BAR: f32 = 10.0;

/// A scroll bar's knob length and how far it moves, for a screen `len` long
/// in a view `room` long.
pub fn thumb(room: f32, len: f32) -> (f32, f32) {
    let track = (room - BAR).max(1.0);
    let knob = (track * room / len.max(1.0)).clamp(24.0_f32.min(track), track);
    (knob, track - knob)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_larger_screen_scrolls_and_a_smaller_one_is_centred() {
        // 200% of a 1000x500 screen: 2000x1000, scrolled to the end.
        let d = fit((800.0, 600.0), (1000, 500), ViewStyle::Custom, 2.0, 1.0, (1.0, 1.0));
        assert_eq!((d.scale, d.x, d.y), (2.0, -1200.0, -400.0));
        // Fits: centred whatever the focus.
        let d = fit((800.0, 600.0), (400, 300), ViewStyle::Custom, 1.0, 1.0, (1.0, 1.0));
        assert_eq!((d.x, d.y), (200.0, 150.0));
        // Shrink never grows past one pixel for one.
        assert_eq!(fit((800.0, 600.0), (400, 300), ViewStyle::Shrink, 1.0, 2.0, (0.0, 0.0)).scale, 0.5);
        assert_eq!(fit((800.0, 600.0), (400, 300), ViewStyle::Stretch, 1.0, 1.0, (0.0, 0.0)).scale, 2.0);
        let (knob, travel) = thumb(600.0, 1000.0);
        assert!(knob > 24.0 && travel > 0.0 && (knob + travel - 590.0).abs() < 0.01);
    }

    #[test]
    fn a_point_of_the_view_is_a_pixel_over_there() {
        let d = fit((800.0, 600.0), (400, 300), ViewStyle::Stretch, 1.0, 1.0, (0.0, 0.0));
        assert_eq!(d.remote(400.0, 300.0), Some((200, 150)));
        assert_eq!(d.local(200, 150), (400.0, 300.0));
        assert_eq!(d.remote(800.0, 10.0), None);
    }

    #[test]
    fn a_renderer_uploads_what_changed_or_everything() {
        let picture = Picture::default();
        let patch = |x| Patch { x, y: 0, w: 1, h: 1, rgba: vec![9, 9, 9, 0] };
        picture.paint((4, 4), &[patch(0)]);
        let seen = picture.pixels.lock().unwrap().version;
        assert_eq!(picture.pixels.lock().unwrap().since(0), None);
        picture.paint((4, 4), &[patch(1), patch(9)]);
        let p = picture.pixels.lock().unwrap();
        assert_eq!(p.since(seen), Some(vec![Area { x: 1, y: 0, w: 1, h: 1 }]));
        assert_eq!(&p.rgba[4..8], &[9, 9, 9, 255]);
    }
}
