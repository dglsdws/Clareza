//! Choice of the graphics adapter.
//!
//! The library takes the first adapter that can draw on the window, even when
//! it lacks what the 3D needs, and the program closed on opening. Here only an
//! adapter able to run the 3D is chosen, in the library's order of preference.

use std::sync::{Arc, OnceLock};

use eframe::egui_wgpu::{RenderState, WgpuConfiguration, WgpuSetup};
use eframe::wgpu;

use crate::renderer::{COLOR_FORMAT, DEPTH_FORMAT};

/// Buffers the 3D vertex shader reads: states and override colors.
const STORAGE_BUFFERS: u32 = 2;

/// What the program asks from an adapter.
fn limits(backend: wgpu::Backend) -> wgpu::Limits {
    let base = if backend == wgpu::Backend::Gl {
        // What even an old OpenGL has, plus what the 3D uses.
        wgpu::Limits {
            max_storage_buffers_per_shader_stage: STORAGE_BUFFERS,
            max_storage_buffer_binding_size: wgpu::Limits::downlevel_defaults()
                .max_storage_buffer_binding_size,
            ..wgpu::Limits::downlevel_webgl2_defaults()
        }
    } else {
        wgpu::Limits::default()
    };
    wgpu::Limits {
        // Windows on 4K screens or larger.
        max_texture_dimension_2d: 8192,
        ..base
    }
}

/// Why the adapter cannot run the 3D; `None`: it can.
fn missing(adapter: &wgpu::Adapter, surface: Option<&wgpu::Surface<'_>>) -> Option<String> {
    if surface.is_some_and(|s| !adapter.is_surface_supported(s)) {
        return Some("cannot draw on the window".into());
    }
    let flags = adapter.get_downlevel_capabilities().flags;
    if !flags.contains(wgpu::DownlevelFlags::VERTEX_STORAGE) {
        return Some("no storage buffers in the vertex shader".into());
    }
    let samples = wgpu::TextureFormatFeatureFlags::MULTISAMPLE_X4;
    for format in [COLOR_FORMAT, DEPTH_FORMAT] {
        let has = adapter.get_texture_format_features(format).flags;
        if !has.contains(samples) {
            return Some(format!("no 4x antialiasing in {format:?}"));
        }
    }
    let mut lacking = None;
    limits(adapter.get_info().backend).check_limits_with_fail_fn(
        &adapter.limits(),
        true,
        |name, needed, has| lacking = Some(format!("{name}: {has}, needs {needed}")),
    );
    lacking
}

/// Order of preference: the library's own.
fn order(kind: wgpu::DeviceType, prefer_integrated: bool) -> u8 {
    match kind {
        wgpu::DeviceType::IntegratedGpu if prefer_integrated => 0,
        wgpu::DeviceType::DiscreteGpu => 1,
        wgpu::DeviceType::IntegratedGpu => 2,
        wgpu::DeviceType::Other => 3,
        wgpu::DeviceType::VirtualGpu => 4,
        wgpu::DeviceType::Cpu => 5,
    }
}

/// The best adapter able to run the 3D, or what each one lacks.
fn choose(
    adapters: &[wgpu::Adapter],
    surface: Option<&wgpu::Surface<'_>>,
    prefer_integrated: bool,
) -> Result<wgpu::Adapter, String> {
    let mut sorted: Vec<_> = adapters.iter().collect();
    sorted.sort_by_key(|a| order(a.get_info().device_type, prefer_integrated));
    let mut refused = Vec::new();
    for adapter in sorted {
        let Some(why) = missing(adapter, surface) else {
            return Ok(adapter.clone());
        };
        let info = adapter.get_info();
        refused.push(format!("{} ({:?}): {why}", info.name, info.backend));
    }
    Err(if refused.is_empty() {
        "no graphics adapter".into()
    } else {
        refused.join("\n")
    })
}

/// The kinds of card able to draw on the window, seen when it opened: only then
/// is the window at hand.
static USABLE: OnceLock<Vec<wgpu::DeviceType>> = OnceLock::new();

/// What the settings show about the graphics.
pub struct InUse {
    pub name: String,
    /// `View::gpu` when the window opened.
    pub at_start: bool,
    pub choice: Choice,
}

/// What the computer lets the user choose.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Choice {
    /// A dedicated card and an integrated one.
    Both,
    OnlyDedicated,
    /// Integrated, virtual or by software.
    NoDedicated,
}

impl Choice {
    fn new(kinds: impl IntoIterator<Item = wgpu::DeviceType>) -> Self {
        let (mut dedicated, mut integrated) = (false, false);
        for kind in kinds {
            dedicated |= kind == wgpu::DeviceType::DiscreteGpu;
            integrated |= kind == wgpu::DeviceType::IntegratedGpu;
        }
        match (dedicated, integrated) {
            (true, true) => Self::Both,
            (true, false) => Self::OnlyDedicated,
            (false, _) => Self::NoDedicated,
        }
    }
}

impl InUse {
    pub fn new(rs: &RenderState, at_start: bool) -> Self {
        Self {
            name: rs.adapter.get_info().name,
            at_start,
            choice: Choice::new(USABLE.get().into_iter().flatten().copied()),
        }
    }
}

/// `strongest`: the most powerful adapter; otherwise the integrated one, when
/// there is one.
pub fn configure(options: &mut WgpuConfiguration, strongest: bool) {
    if let WgpuSetup::CreateNew(setup) = &mut options.wgpu_setup {
        setup.native_adapter_selector = Some(Arc::new(move |adapters, surface| {
            let usable = adapters.iter().filter(|a| missing(a, surface).is_none());
            let _ = USABLE.set(usable.map(|a| a.get_info().device_type).collect());
            choose(adapters, surface, !strongest)
        }));
        setup.device_descriptor = Arc::new(|adapter| wgpu::DeviceDescriptor {
            label: Some("clareza-device"),
            required_limits: limits(adapter.get_info().backend),
            ..Default::default()
        });
    }
}

#[cfg(test)]
#[path = "gpu_tests.rs"]
mod tests;
