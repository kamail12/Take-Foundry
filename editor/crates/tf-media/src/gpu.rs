// Take Foundry, https://github.com/kamail12/Take-Foundry
// Copyright 2026 kamail12 and Take Foundry contributors
// SPDX-License-Identifier: Apache-2.0

//! The graphics processor: draws lists of full-screen passes and lends out textures for them.
//! Metal, Direct3D 12 and Vulkan look the same from here.

use bytemuck::{Pod, Zeroable};
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use tf_core::{CoreError, Result};
use wgpu::TextureFormat;

/// Every picture on its way to the output.
pub const WORK: TextureFormat = TextureFormat::Rgba16Float;
/// Moments that motion blur can average.
pub const MOMENTS: usize = 16;

/// Mirrors `Params` in shader.wgsl.
#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
pub struct Params {
    pub inv: [[f32; 4]; MOMENTS * 3],
    pub crop: [f32; 4],
    pub orient: [f32; 4],
    pub size: [f32; 4],
    pub kind: [f32; 4],
    pub light: [f32; 4],
    pub tint: [f32; 4],
    pub lens: [f32; 4],
    pub edge: [f32; 4],
    pub mask: [f32; 4],
    pub form: [f32; 4],
    pub key: [f32; 4],
    pub soft: [f32; 4],
    pub c0: [f32; 4],
    pub c1: [f32; 4],
    pub step: [f32; 4],
    pub more: [f32; 4],
}
const STRIDE: usize = std::mem::size_of::<Params>();
const _: () = assert!(STRIDE.is_multiple_of(256));

impl Default for Params {
    fn default() -> Self {
        Self { crop: [0.0, 0.0, 1.0, 1.0], orient: [1.0, 0.0, 0.0, 1.0], ..Self::zeroed() }
    }
}

#[derive(Debug)]
pub struct Tex {
    pub w: usize,
    pub h: usize,
    pub texture: wgpu::Texture,
    pub view: wgpu::TextureView,
}

/// Tells when a submission is done.
pub type Ticket = Option<wgpu::SubmissionIndex>;

type PipeKey = (&'static str, TextureFormat, bool);

#[derive(Debug)]
pub struct Gpu {
    pub device: wgpu::Device,
    pub queue: wgpu::Queue,
    module: wgpu::ShaderModule,
    group: wgpu::BindGroupLayout,
    layout: wgpu::PipelineLayout,
    sampler: wgpu::Sampler,
    pipes: Mutex<HashMap<PipeKey, wgpu::RenderPipeline>>,
    /// Stands in where a pass needs no second picture.
    blank: wgpu::TextureView,
    fault: Arc<Mutex<Option<String>>>,
    pub name: String,
}

fn broken(what: impl std::fmt::Display) -> CoreError {
    CoreError::new("graphics_failed", format!("The graphics processor cannot be used: {what}"))
}

/// Something to draw.
pub struct Draw<'a> {
    pub pass: &'static str,
    pub params: Params,
    pub a: Option<&'a wgpu::TextureView>,
    pub b: Option<&'a wgpu::TextureView>,
    /// Pixels to touch: x, y, width, height.
    pub area: Option<[u32; 4]>,
}

impl Default for Draw<'_> {
    fn default() -> Self {
        Self { pass: "copy", params: Params::default(), a: None, b: None, area: None }
    }
}

/// What becomes of the target's old content.
#[derive(Clone, Copy, PartialEq)]
pub enum Onto {
    /// Transparent first, which costs nothing.
    Clear,
    /// Drawn over.
    Over,
}

struct Pass {
    key: PipeKey,
    params: Params,
    a: wgpu::TextureView,
    b: wgpu::TextureView,
    to: wgpu::TextureView,
    onto: Onto,
    area: Option<[u32; 4]>,
}

/// Passes of one picture and the textures they use.
#[derive(Default)]
pub struct Recorder {
    passes: Vec<Pass>,
    pool: Vec<(Arc<Tex>, u64)>,
    uniforms: Option<wgpu::Buffer>,
    clock: u64,
}

impl Gpu {
    /// One for the whole program.
    pub fn shared() -> Result<Arc<Self>> {
        static SHARED: Mutex<Option<Arc<Gpu>>> = Mutex::new(None);
        let mut slot = SHARED.lock().unwrap();
        // After a lost device the next renderer begins with a new one.
        if let Some(g) = slot.as_ref().filter(|g| g.fault.lock().unwrap().is_none()) {
            return Ok(g.clone());
        }
        let g = Arc::new(Self::new()?);
        *slot = Some(g.clone());
        Ok(g)
    }

    fn new() -> Result<Self> {
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle());
        let options = wgpu::RequestAdapterOptions { power_preference: wgpu::PowerPreference::HighPerformance, ..Default::default() };
        let adapter = pollster::block_on(instance.request_adapter(&options)).map_err(broken)?;
        let wanted = wgpu::DeviceDescriptor {
            required_features: adapter.features() & (wgpu::Features::TEXTURE_FORMAT_16BIT_NORM | wgpu::Features::TEXTURE_ADAPTER_SPECIFIC_FORMAT_FEATURES),
            required_limits: adapter.limits(),
            ..Default::default()
        };
        let (device, queue) = pollster::block_on(adapter.request_device(&wanted)).map_err(broken)?;
        let fault = Arc::new(Mutex::new(None));
        let (first, second) = (fault.clone(), fault.clone());
        // The first one names the cause, later ones only follow from it.
        let note = |slot: &Mutex<Option<String>>, what: String| {
            slot.lock().unwrap().get_or_insert(what);
        };
        device.on_uncaptured_error(Arc::new(move |e| note(&first, e.to_string())));
        device.set_device_lost_callback(move |_, why| note(&second, why));
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor { label: None, source: wgpu::ShaderSource::Wgsl(include_str!("shader.wgsl").into()) });
        if let Some(m) = pollster::block_on(module.get_compilation_info()).messages.iter().find(|m| m.message_type == wgpu::CompilationMessageType::Error) {
            let line = m.location.map_or(0, |l| l.line_number);
            return Err(broken(format!("shader line {line}: {}", m.message)));
        }
        let entry = |binding, ty| wgpu::BindGroupLayoutEntry { binding, visibility: wgpu::ShaderStages::FRAGMENT, ty, count: None };
        let picture = wgpu::BindingType::Texture { sample_type: wgpu::TextureSampleType::Float { filterable: true }, view_dimension: wgpu::TextureViewDimension::D2, multisampled: false };
        let numbers = wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Uniform, has_dynamic_offset: true, min_binding_size: wgpu::BufferSize::new(STRIDE as u64) };
        let group = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: None,
            entries: &[entry(0, numbers), entry(1, picture), entry(2, picture), entry(3, wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering))],
        });
        let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor { bind_group_layouts: &[Some(&group)], ..Default::default() });
        let linear = wgpu::FilterMode::Linear;
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor { mag_filter: linear, min_filter: linear, ..Default::default() });
        let blank = texture(&device, 1, 1, TextureFormat::Rgba8Unorm).create_view(&Default::default());
        Ok(Self { module, group, layout, sampler, pipes: Mutex::default(), blank, fault, name: adapter.get_info().name, device, queue })
    }

    /// Reports what went wrong since the last look, if anything.
    pub fn check(&self) -> Result<()> {
        self.fault.lock().unwrap().as_ref().map_or(Ok(()), |f| Err(broken(f)))
    }

    /// Texture with these premultiplied RGBA bytes.
    pub fn upload(&self, w: usize, h: usize, rgba: &[u8]) -> Tex {
        let t = texture(&self.device, w, h, TextureFormat::Rgba8Unorm);
        let row = wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(w as u32 * 4), rows_per_image: None };
        self.queue.write_texture(t.as_image_copy(), &rgba[..w * h * 4], row, t.size());
        Tex { w, h, view: t.create_view(&Default::default()), texture: t }
    }

    fn pipe(&self, key: PipeKey) -> wgpu::RenderPipeline {
        let mut pipes = self.pipes.lock().unwrap();
        let make = || {
            let (entry, format, over) = key;
            let target = wgpu::ColorTargetState { format, blend: over.then_some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING), write_mask: wgpu::ColorWrites::ALL };
            self.device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(entry),
                layout: Some(&self.layout),
                vertex: wgpu::VertexState { module: &self.module, entry_point: Some("vs"), compilation_options: Default::default(), buffers: &[] },
                fragment: Some(wgpu::FragmentState { module: &self.module, entry_point: Some(entry), compilation_options: Default::default(), targets: &[Some(target)] }),
                primitive: Default::default(),
                depth_stencil: None,
                multisample: Default::default(),
                multiview_mask: None,
                cache: None,
            })
        };
        pipes.entry(key).or_insert_with(make).clone()
    }

    /// Waits until everything up to this submission is drawn.
    pub fn wait(&self, ticket: &Ticket) -> Result<()> {
        self.device.poll(wgpu::PollType::Wait { submission_index: ticket.clone(), timeout: None }).map_err(broken)?;
        self.check()
    }

    /// Starts copying an RGBA8 texture into memory. The picture can be taken once it is there.
    pub fn fetch(&self, from: &Tex) -> Fetch {
        let row = (from.w * 4).next_multiple_of(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT as usize);
        let usage = wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ;
        let buffer = self.device.create_buffer(&wgpu::BufferDescriptor { label: None, size: (row * from.h) as u64, usage, mapped_at_creation: false });
        let mut e = self.device.create_command_encoder(&Default::default());
        let layout = wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(row as u32), rows_per_image: None };
        e.copy_texture_to_buffer(from.texture.as_image_copy(), wgpu::TexelCopyBufferInfo { buffer: &buffer, layout }, from.texture.size());
        let ticket = self.queue.submit([e.finish()]);
        let (tx, mapped) = std::sync::mpsc::channel();
        buffer.slice(..).map_async(wgpu::MapMode::Read, move |r| {
            let _ = tx.send(r);
        });
        Fetch { buffer, ticket, mapped, w: from.w, row }
    }
}

/// A picture on its way from the graphics processor.
pub struct Fetch {
    buffer: wgpu::Buffer,
    ticket: Ticket,
    mapped: std::sync::mpsc::Receiver<std::result::Result<(), wgpu::BufferAsyncError>>,
    w: usize,
    row: usize,
}

impl Fetch {
    pub fn take(self, gpu: &Gpu, out: &mut [u8]) -> Result<()> {
        gpu.wait(&self.ticket)?;
        self.mapped.recv().map_err(broken)?.map_err(broken)?;
        let bytes = self.buffer.slice(..).get_mapped_range().map_err(broken)?;
        for (to, line) in out.chunks_exact_mut(self.w * 4).zip(bytes.chunks_exact(self.row)) {
            to.copy_from_slice(&line[..self.w * 4]);
        }
        Ok(())
    }
}

fn texture(device: &wgpu::Device, w: usize, h: usize, format: TextureFormat) -> wgpu::Texture {
    use wgpu::TextureUsages as U;
    device.create_texture(&wgpu::TextureDescriptor {
        label: None,
        size: wgpu::Extent3d { width: w as u32, height: h as u32, depth_or_array_layers: 1 },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage: U::TEXTURE_BINDING | U::RENDER_ATTACHMENT | U::COPY_SRC | U::COPY_DST,
        view_formats: &[],
        texture_binding_view_dimension: None,
    })
}

impl Recorder {
    /// Texture for this picture. Once nobody holds it any more, a later pass may use it again,
    /// also within the same picture, because passes run in the order they were added.
    pub fn texture(&mut self, gpu: &Gpu, w: usize, h: usize, format: TextureFormat) -> Arc<Tex> {
        let clock = self.clock;
        let free = |t: &(Arc<Tex>, u64)| Arc::strong_count(&t.0) == 1 && (t.0.w, t.0.h, t.0.texture.format()) == (w, h, format);
        if let Some((t, used)) = self.pool.iter_mut().find(|t| free(t)) {
            *used = clock;
            return t.clone();
        }
        let t = texture(&gpu.device, w, h, format);
        let t = Arc::new(Tex { w, h, view: t.create_view(&Default::default()), texture: t });
        self.pool.push((t.clone(), clock));
        t
    }

    pub fn draw(&mut self, gpu: &Gpu, d: Draw, to: &wgpu::TextureView, format: TextureFormat, onto: Onto) {
        let view = |v: Option<&wgpu::TextureView>| v.unwrap_or(&gpu.blank).clone();
        self.passes.push(Pass { key: (d.pass, format, onto == Onto::Over), params: d.params, a: view(d.a), b: view(d.b), to: to.clone(), onto, area: d.area });
    }

    /// Draws into a new working texture of size `w` x `h`.
    pub fn made(&mut self, gpu: &Gpu, d: Draw, w: usize, h: usize) -> Arc<Tex> {
        let out = self.texture(gpu, w, h, WORK);
        self.draw(gpu, d, &out.view, WORK, Onto::Clear);
        out
    }

    /// Hands everything over to the graphics processor.
    pub fn submit(&mut self, gpu: &Gpu) -> Ticket {
        self.clock += 1;
        let need = (self.passes.len() * STRIDE) as u64;
        if self.uniforms.as_ref().is_none_or(|b| b.size() < need) {
            let usage = wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST;
            self.uniforms = Some(gpu.device.create_buffer(&wgpu::BufferDescriptor { label: None, size: need.max(16 * STRIDE as u64).next_power_of_two(), usage, mapped_at_creation: false }));
        }
        let numbers = self.uniforms.as_ref().unwrap();
        let all: Vec<Params> = self.passes.iter().map(|p| p.params).collect();
        gpu.queue.write_buffer(numbers, 0, bytemuck::cast_slice(&all));
        let mut e = gpu.device.create_command_encoder(&Default::default());
        for (i, p) in self.passes.drain(..).enumerate() {
            let block = wgpu::BufferBinding { buffer: numbers, offset: 0, size: wgpu::BufferSize::new(STRIDE as u64) };
            let bind = |binding, resource| wgpu::BindGroupEntry { binding, resource };
            let group = gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: None,
                layout: &gpu.group,
                entries: &[
                    bind(0, wgpu::BindingResource::Buffer(block)),
                    bind(1, wgpu::BindingResource::TextureView(&p.a)),
                    bind(2, wgpu::BindingResource::TextureView(&p.b)),
                    bind(3, wgpu::BindingResource::Sampler(&gpu.sampler)),
                ],
            });
            let load = if p.onto == Onto::Over { wgpu::LoadOp::Load } else { wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT) };
            let to = wgpu::RenderPassColorAttachment { view: &p.to, resolve_target: None, depth_slice: None, ops: wgpu::Operations { load, store: wgpu::StoreOp::Store } };
            let mut pass = e.begin_render_pass(&wgpu::RenderPassDescriptor { color_attachments: &[Some(to)], ..Default::default() });
            if let Some([x, y, w, h]) = p.area {
                pass.set_scissor_rect(x, y, w, h);
            }
            pass.set_pipeline(&gpu.pipe(p.key));
            pass.set_bind_group(0, &group, &[(i * STRIDE) as u32]);
            pass.draw(0..3, 0..1);
        }
        let index = gpu.queue.submit([e.finish()]);
        // Sizes that are no longer in use give their memory back.
        let clock = self.clock;
        self.pool.retain(|(t, used)| Arc::strong_count(t) > 1 || clock - used < 60);
        index
    }

    /// Forgets passes that were never submitted.
    pub fn restart(&mut self) {
        self.passes.clear();
    }

    pub fn rest(&mut self) {
        self.passes.clear();
        self.pool.clear();
    }
}
