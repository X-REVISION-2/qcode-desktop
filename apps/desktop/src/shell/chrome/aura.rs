//! The prompt's aura: a Rune effect drawn into the composer's effect slot (`stories::editor`). The
//! slot's mark says which slot it is; its data says which effect (`AURA_STYLES`, by index), the
//! colour, intensity and radius the playground set. Nothing is built while no aura is shown.

use std::cell::Cell;

use rune::compose::Frame;
use rune::render::{EffectSite, KIND_EFFECT};
use rune::wgpu;
use rune_fx::*;

use crate::App;

pub const MARK: u32 = 0x4155 << 16;

thread_local! {
    static SHOWN: Cell<bool> = const { Cell::new(false) };
}

/// The composer's aura is on screen: the window keeps drawing frames for it.
pub fn set_shown(on: bool) {
    SHOWN.with(|s| s.set(on));
}

fn shown() -> bool {
    SHOWN.with(Cell::get)
}

pub fn is_mark(mark: u32) -> bool {
    mark == MARK
}

#[derive(Default)]
pub struct AuraGfx {
    fx: Option<Cache>,
    at: Vec<u32>,
}

struct Cache {
    device_key: rune::compose::DeviceKey,
    format: wgpu::TextureFormat,
    fx: FxRenderer,
}

impl AuraGfx {
    pub fn draws_own(&self) -> bool {
        shown()
    }

    pub fn animating(&self) -> bool {
        shown()
    }

    /// Builds this frame's aura layers. False when no aura slot is on screen.
    pub fn prepare(&mut self, f: &mut Frame<'_, App>) -> bool {
        let t = f.rt.t as f32;
        let mut at: Vec<u32> = Vec::new();
        let mut layers: Vec<FxLayer> = Vec::new();
        let mut placements: Vec<FxSlot> = Vec::new();
        for (n, i) in f.rt.instances.iter().enumerate() {
            let mark = (i.border[0] as u32 & 0xFFFF) | (i.border[1] as u32 & 0xFFFF) << 16;
            if i.params[1] != KIND_EFFECT || mark != MARK {
                continue;
            }
            let k = i.params[3];
            let [x, y, w, h] = i.rect.map(|v| v / k);
            let r = i.radii.iter().fold(0.0f32, |a, v| a.max(v.abs())) / k;
            let Some(l) = layer(i.uv, Shape::rounded(x, y, w, h, r), t) else { continue };
            at.push(n as u32);
            layers.push(l);
            placements.push(FxSlot::default().scale(k).clip(i.clip, i.fade));
        }
        SHOWN.with(|s| s.set(!layers.is_empty()));
        self.at = at;
        if layers.is_empty() {
            return false;
        }
        let (device, queue, size) = (f.device, f.queue, f.size);
        let device_key = f.device_key();
        if self.fx.as_ref().is_none_or(|c| c.device_key != device_key || c.format != f.format) {
            self.fx = None;
            let mut fx = FxRenderer::new(device, f.format, FxOptions { dither: true });
            fx.add_format(device, wgpu::TextureFormat::Rgba16Float);
            self.fx = Some(Cache { device_key, format: f.format, fx });
        }
        let Some(cache) = self.fx.as_mut() else { return false };
        cache.fx.set_srgb_blend(f.srgb_blend());
        cache.fx.prepare_with_encoder(device, queue, f.encoder, &FxFrame { viewport: [size.0, size.1], scale: 1.0, layers: &layers, backdrop: None, sources: &[] }, &placements);
        true
    }

    /// Draws the aura slot `site` into the open pass.
    pub fn draw(&self, pass: &mut wgpu::RenderPass<'_>, site: &EffectSite<'_>) {
        let Some(cache) = &self.fx else { return };
        let Some(k) = self.at.iter().position(|n| *n == site.index) else { return };
        cache.fx.draw_layer_in(pass, site.format, site.origin, k);
    }
}

/// `d`: style (index in `AURA_STYLES`), colour as 0xRRGGBB, intensity and radius.
fn layer(d: [f32; 4], shape: Shape, t: f32) -> Option<FxLayer> {
    let color = rgb(d[1] as u32);
    let fx = match d[0] as u32 {
        1 => Fx::glow(GlowParams { style: GlowStyle::Soft, color, intensity: d[2], radius: d[3], ..Default::default() }),
        2 => Fx::glow(GlowParams { style: GlowStyle::Neon, color, intensity: d[2], radius: d[3], ..Default::default() }),
        3 => Fx::glow(GlowParams { style: GlowStyle::Aura, color, intensity: d[2], radius: d[3], rim_width: (d[3] / 24.0).clamp(0.2, 3.0), inner: 0.5, aura_speed: 0.25, ..Default::default() }),
        4 => Fx::pulse(PulseParams { style: PulseStyle::Radar, color, intensity: d[2], ..Default::default() }),
        5 => Fx::electric(ElectricParams { style: ElectricStyle::Border, color, intensity: d[2], ..Default::default() }),
        _ => return None,
    };
    Some(fx.on(shape).at(t))
}
