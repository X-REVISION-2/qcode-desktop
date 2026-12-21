//! The composer's purple aura and Playground previews. Each window owns its
//! own render state so an idle or reduced-motion window can stop drawing.

use rune::compose::Frame;
use rune::render::{EffectSite, KIND_EFFECT};
use rune::wgpu;
use rune_fx::*;

use crate::App;

pub const MARK: u32 = 0x4155 << 16;
pub const PURPLE: u32 = MARK | 1;

pub fn is_mark(mark: u32) -> bool {
    matches!(mark, MARK | PURPLE)
}

#[derive(Default)]
pub struct AuraGfx {
    fx: Option<Cache>,
    frame: AuraFrame,
}

#[derive(Default)]
enum AuraFrame {
    #[default]
    Hidden,
    Still(Vec<u32>),
    Moving(Vec<u32>),
}

impl AuraFrame {
    fn step(&mut self, slots: Vec<u32>, reduced: bool) {
        *self = match (slots.is_empty(), reduced) {
            (true, _) => Self::Hidden,
            (_, true) => Self::Still(slots),
            _ => Self::Moving(slots),
        };
    }
}

struct Cache {
    device_key: rune::compose::DeviceKey,
    format: wgpu::TextureFormat,
    fx: FxRenderer,
}

impl AuraGfx {
    pub fn draws_own(&self) -> bool {
        !matches!(self.frame, AuraFrame::Hidden)
    }

    pub fn animating(&self) -> bool {
        matches!(self.frame, AuraFrame::Moving(_))
    }

    /// Builds this frame's aura layers. False when no aura slot is on screen.
    pub fn prepare(&mut self, f: &mut Frame<'_, App>) -> bool {
        let reduced = *f.rt.state.appearance_state.reduced_motion;
        let t = if reduced { 0.0 } else { f.rt.t as f32 };
        let mut at: Vec<u32> = Vec::new();
        let mut layers: Vec<FxLayer> = Vec::new();
        let mut placements: Vec<FxSlot> = Vec::new();
        for (n, i) in f.rt.instances.iter().enumerate() {
            let mark = (i.border[0] as u32 & 0xFFFF) | (i.border[1] as u32 & 0xFFFF) << 16;
            if i.params[1] != KIND_EFFECT || !is_mark(mark) {
                continue;
            }
            let k = i.params[3];
            let [x, y, w, h] = i.rect.map(|v| v / k);
            let r = i.radii.iter().fold(0.0f32, |a, v| a.max(v.abs())) / k;
            let shape = Shape::rounded(x, y, w, h, r);
            let l = if mark == PURPLE {
                let dark = i.uv[0] > 0.5;
                Fx::glow(GlowParams {
                    style: GlowStyle::Aura, color: rgb(i.uv[1] as u32), core: rgb(0xc16aff),
                    third: rgb(0x7744ee), intensity: i.uv[2], radius: i.uv[3], inner: 0.14,
                    occlusion: if dark { 0.5 } else { 1.0 }, hot: if dark { 0.29 } else { 0.0 },
                    aura_speed: 0.085, rim_width: 0.6, breathe: 0.08, breathe_period: 4.2,
                    ..Default::default()
                }).on(shape).at(t)
            } else {
                let Some(l) = layer(i.uv, shape, t) else { continue };
                l
            };
            at.push(n as u32);
            layers.push(l);
            placements.push(FxSlot::default().scale(k).clip(i.clip, i.fade));
        }
        self.frame.step(at, reduced);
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
        let (AuraFrame::Still(at) | AuraFrame::Moving(at)) = &self.frame else { return };
        let Some(k) = at.iter().position(|n| *n == site.index) else { return };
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
