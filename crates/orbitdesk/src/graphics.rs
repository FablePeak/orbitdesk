//! What this computer can draw with, found the way nsh looks for it, so the
//! screens know before they try.
//!
//! Without a graphics card two things go wrong on their own. On Windows, the
//! 3D plate's shader takes the Basic Render Driver first, and the other
//! computer's screen then finds no adapter: the plate isn't started there. And
//! that driver shows the screen at a few pictures a second, so there, as where
//! there is no adapter at all, the screen is drawn by the processor instead.

use nsh_gpu::wgpu;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Graphics {
    Card,
    /// An adapter that is the processor: Windows' Basic Render Driver,
    /// llvmpipe, a software Vulkan.
    Processor,
    /// None: nothing made for one is drawn.
    Nothing,
}

impl Graphics {
    /// Whether the other computer's screen, its camera and recordings are
    /// drawn by the processor, from the first picture on. Through the Basic
    /// Render Driver they come at 3 a second with two cores busy, by the
    /// processor at 15 with a fifth of one; llvmpipe and lavapipe keep up.
    pub fn by_processor(self) -> bool {
        match self {
            Graphics::Card => false,
            Graphics::Processor => cfg!(windows),
            Graphics::Nothing => true,
        }
    }

    /// Whether the 3D plate may be started.
    pub fn plate(self) -> bool {
        match self {
            Graphics::Card => true,
            Graphics::Processor => !cfg!(windows),
            Graphics::Nothing => false,
        }
    }
}

/// The adapter nsh's views would get, going through its backends in its
/// order. Blocks.
pub fn probe() -> Graphics {
    // Every Mac that runs this has Metal.
    if cfg!(target_os = "macos") {
        return Graphics::Card;
    }
    let order: &[wgpu::Backends] = if cfg!(windows) {
        &[wgpu::Backends::DX12, wgpu::Backends::PRIMARY.union(wgpu::Backends::GL)]
    } else {
        &[wgpu::Backends::GL, wgpu::Backends::PRIMARY]
    };
    let Ok(runtime) = tokio::runtime::Builder::new_current_thread().build() else { return Graphics::Card };
    for (i, &backends) in order.iter().enumerate() {
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor {
            backends,
            flags: wgpu::InstanceFlags::empty(),
            ..wgpu::InstanceDescriptor::new_without_display_handle()
        });
        let power = if cfg!(windows) && backends == wgpu::Backends::DX12 {
            wgpu::PowerPreference::None
        } else {
            wgpu::PowerPreference::HighPerformance
        };
        let options = wgpu::RequestAdapterOptions { power_preference: power, ..Default::default() };
        let Ok(adapter) = runtime.block_on(instance.request_adapter(&options)) else { continue };
        let processor = adapter.get_info().device_type == wgpu::DeviceType::Cpu;
        // Windows takes a software adapter only from the last backends, where
        // a card another one offers sorts ahead of it.
        if processor && cfg!(windows) && i + 1 < order.len() {
            continue;
        }
        tracing::info!("drawing with {} ({:?})", adapter.get_info().name, adapter.get_info().backend);
        return if processor { Graphics::Processor } else { Graphics::Card };
    }
    tracing::warn!("no graphics adapter: screens are drawn by the processor");
    Graphics::Nothing
}
