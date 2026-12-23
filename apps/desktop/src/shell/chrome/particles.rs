//! One instanced draw per visible particle surface. Pin coordinates are uploaded
//! once. Only the clock and the slot's transform, palette and clip change per frame.
use std::collections::HashMap;

use opencode_ui::{palette::Pal, qcode_wordmark as logo};
use rune::compose::{DeviceKey, Frame};
use rune::render::{EffectSite, KIND_EFFECT};
use rune::wgpu::{self, util::DeviceExt};
use rune::{Color, El, el};

use crate::App;

const MARK: u32 = 0x5143 << 16;
pub const PANE: u32 = MARK | 1;
pub const COMPOSER: u32 = MARK | 2;
pub const WORDMARK: u32 = MARK | 3;
pub const ABOUT: u32 = MARK | 4;

pub fn is_mark(mark: u32) -> bool {
    matches!(mark, PANE | COMPOSER | WORDMARK | ABOUT)
}

pub fn field(p: &Pal, mark: u32) -> El {
    let edge = Some(0.0);
    el().key("mode-stars")
        .pin(edge, edge, edge, edge)
        .inert()
        .a11y_hidden()
        .transition(rune::Transition::none())
        .effect(mark)
        .effect_data([u8::from(p.dark) as f32, 0.0, 0.0, 0.0])
}

pub fn wordmark(mark: u32, p: &Pal, stem: Color, weak: Color) -> El {
    let pack = |c: Color| {
        let [r, g, b] = [c.r, c.g, c.b].map(|v| (rune::color::srgb_encode(v) * 255.0).round() as u32);
        ((r << 16) | (g << 8) | b) as f32
    };
    el().key("infinity-mark")
        .inert()
        .a11y_hidden()
        .effect_bleed(100.0)
        .transition(rune::Transition::none())
        .effect(mark)
        .effect_data([u8::from(p.dark) as f32, pack(stem), pack(weak), weak.a])
}

#[derive(Default)]
enum Motion {
    #[default]
    Hidden,
    Still(f32),
    Playing {
        now: f64,
        phase: f64,
        level: f32,
    },
}

enum Event {
    Hidden,
    Reduce(f32),
    Frame { now: f64, target: f32, logo: bool },
}

impl Motion {
    fn step(&mut self, event: Event) {
        *self = match (&*self, event) {
            (_, Event::Hidden) => Self::Hidden,
            (_, Event::Reduce(level)) => Self::Still(level),
            (Self::Still(level), Event::Frame { now, .. }) => Self::Playing { now, phase: 3.0, level: *level },
            (Self::Hidden, Event::Frame { now, .. }) => Self::Playing { now, phase: 0.0, level: 0.0 },
            (Self::Playing { now: last, phase, level }, Event::Frame { now, target, logo }) => {
                // Orbit phase always moves forward. Only the scatter and collection
                // retrace their paths, even when the user changes modes mid-flight.
                let dt = (now - last).max(0.0);
                let span = if !logo {
                    0.48
                } else if target > *level {
                    1.96
                } else {
                    crate::modes::RETURN_SECS
                };
                let step = (dt / span) as f32;
                let level = if logo && target < *level {
                    // Ease into the pin grid. Taking the root first also handles
                    // reversing a partial burst without skipping a position.
                    (level.sqrt() - step).max(0.0).powi(2)
                } else {
                    *level + (target - *level).clamp(-step, step)
                };
                let speed = if logo { 1.0 } else { 0.15 + 0.85 * level as f64 };
                Self::Playing { now, phase: phase + dt * speed, level }
            }
        };
    }
}

#[derive(Default)]
pub struct Particles {
    gpu: Option<Gpu>,
    // A newly visible wordmark bursts even when the sky is already moving.
    motion: [Motion; 4],
}

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct Uniform {
    frame: [f32; 4],
    clip: [f32; 4],
    fade: [u32; 4],
    rect: [f32; 4],
    palette: [f32; 4],
    params: [f32; 4],
    motion: [f32; 4],
}

struct Gpu {
    key: DeviceKey,
    shader: wgpu::ShaderModule,
    layout: wgpu::BindGroupLayout,
    pipelines: HashMap<wgpu::TextureFormat, wgpu::RenderPipeline>,
    slots: Vec<(wgpu::Buffer, wgpu::BindGroup)>,
    used: usize,
    seeds: wgpu::Buffer,
    count: u32,
}

impl Particles {
    pub fn visible(&self) -> bool {
        self.motion.iter().any(|m| !matches!(m, Motion::Hidden))
    }

    pub fn animating(&self) -> bool {
        self.motion.iter().any(|m| matches!(m, Motion::Playing { .. }))
    }

    pub fn prepare(&mut self, f: &Frame<'_, App>) {
        let mut shown = [false; 4];
        let mode = crate::modes::current(&f.rt.state).mode;
        if mode != crate::modes::Mode::Standard || crate::modes::returning(&f.rt.state) {
            for i in f.rt.instances.iter().filter(|i| i.params[1] == KIND_EFFECT) {
                let Some(mark) = i.effect_mark() else { continue };
                if is_mark(mark) {
                    shown[(mark - PANE) as usize] = true;
                }
            }
        }
        for (n, (motion, visible)) in self.motion.iter_mut().zip(shown).enumerate() {
            let mark = PANE + n as u32;
            let target = match mode {
                crate::modes::Mode::Infinity => 1.0,
                crate::modes::Mode::Ultra if mark == COMPOSER => 0.66,
                _ => 0.0,
            };
            motion.step(if !visible {
                Event::Hidden
            } else if *f.rt.state.appearance_state.reduced_motion {
                Event::Reduce(target)
            } else {
                Event::Frame { now: f.rt.t, target, logo: mark >= WORDMARK }
            });
        }
        if !self.visible() {
            return;
        }
        let key = f.device_key();
        if self.gpu.as_ref().is_none_or(|gpu| gpu.key != key) {
            self.gpu = Some(Gpu::new(f.device, key));
        }
        if let Some(gpu) = &mut self.gpu {
            gpu.used = 0;
        }
    }

    pub fn draw(
        &mut self,
        pass: &mut wgpu::RenderPass<'_>,
        site: &EffectSite<'_>,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
    ) {
        let (time, level) = match self.motion[(site.mark - PANE) as usize] {
            Motion::Hidden => return,
            Motion::Still(level) => (3.0, level),
            Motion::Playing { phase, level, .. } => (phase as f32, level),
        };
        let Some(gpu) = self.gpu.as_mut() else { return };
        let i = site.instance;
        let scale = i.params[3];
        if scale <= 0.0 || i.rect[2] <= 0.0 || i.rect[3] <= 0.0 {
            return;
        }
        let area = i.rect[2] * i.rect[3] / (scale * scale);
        let count = match site.mark {
            PANE => (area / 3600.0).clamp(60.0, 620.0) as u32,
            COMPOSER => (area / 1450.0).clamp(22.0, 160.0) as u32,
            _ => gpu.count,
        };
        let data = Uniform {
            frame: [site.origin[0], site.origin[1], site.size[0] as f32, site.size[1] as f32],
            clip: i.clip,
            fade: i.fade,
            rect: i.rect,
            palette: i.uv,
            params: [time, scale, (site.mark - MARK) as f32, u8::from(site.srgb_blend) as f32],
            motion: [level, 0.0, 0.0, 0.0],
        };
        if gpu.used == gpu.slots.len() {
            let uniform = device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("Infinity slot"),
                size: std::mem::size_of::<Uniform>() as u64,
                usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            });
            let bind = device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("Infinity slot"),
                layout: &gpu.layout,
                entries: &[wgpu::BindGroupEntry { binding: 0, resource: uniform.as_entire_binding() }],
            });
            gpu.slots.push((uniform, bind));
        }
        let (buffer, bind) = &gpu.slots[gpu.used];
        gpu.used += 1;
        queue.write_buffer(buffer, 0, bytemuck::bytes_of(&data));
        let pipeline =
            gpu.pipelines.entry(site.format).or_insert_with(|| pipeline(device, &gpu.shader, &gpu.layout, site.format));
        pass.set_pipeline(pipeline);
        pass.set_bind_group(0, bind, &[]);
        pass.set_vertex_buffer(0, gpu.seeds.slice(..));
        pass.draw(0..4, 0..count.min(gpu.count));
    }
}

impl Gpu {
    fn new(device: &wgpu::Device, key: DeviceKey) -> Self {
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("Infinity"),
            source: wgpu::ShaderSource::Wgsl(
                format!("{}\n{}", rune::render::CLIP_WGSL, include_str!("particles.wgsl")).into(),
            ),
        });
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("Infinity slot"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                count: None,
            }],
        });
        // Each lit square breaks into nine grains. Match the logo's actual pin
        // geometry, including the lighter counters, down to the first frame.
        let size = logo::PIN_SIZE / 3.0;
        let mut pins = Vec::new();
        for (col, row, pin) in logo::pins() {
            let offset = |cell: usize, part: usize| cell as f64 * logo::PITCH + logo::PIN_INSET + (part as f64 + 0.5) * size;
            for n in 0..9 {
                pins.push([
                    (offset(col, n % 3) / logo::WIDTH) as f32,
                    (offset(row, n / 3) / logo::HEIGHT) as f32,
                    (size / logo::WIDTH) as f32,
                    pin as f32,
                ]);
            }
        }
        let seeds = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("qcode pins"),
            contents: bytemuck::cast_slice(&pins),
            usage: wgpu::BufferUsages::VERTEX,
        });
        Self { key, shader, layout, pipelines: HashMap::new(), slots: Vec::new(), used: 0, seeds, count: pins.len() as u32 }
    }
}

fn pipeline(
    device: &wgpu::Device,
    shader: &wgpu::ShaderModule,
    bindings: &wgpu::BindGroupLayout,
    format: wgpu::TextureFormat,
) -> wgpu::RenderPipeline {
    let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some("Infinity"),
        bind_group_layouts: &[Some(bindings)],
        immediate_size: 0,
    });
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("Infinity"),
        layout: Some(&layout),
        vertex: wgpu::VertexState {
            module: shader,
            entry_point: Some("vs"),
            compilation_options: Default::default(),
            buffers: &[Some(wgpu::VertexBufferLayout {
                array_stride: 16,
                step_mode: wgpu::VertexStepMode::Instance,
                attributes: &wgpu::vertex_attr_array![0 => Float32x4],
            })],
        },
        fragment: Some(wgpu::FragmentState {
            module: shader,
            entry_point: Some("fs"),
            compilation_options: Default::default(),
            targets: &[Some(wgpu::ColorTargetState {
                format,
                blend: Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING),
                write_mask: wgpu::ColorWrites::ALL,
            })],
        }),
        primitive: wgpu::PrimitiveState { topology: wgpu::PrimitiveTopology::TriangleStrip, ..Default::default() },
        depth_stencil: None,
        multisample: wgpu::MultisampleState::default(),
        multiview_mask: None,
        cache: None,
    })
}
