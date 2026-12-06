//! FSR 3.1's temporal upscaler (`fsr3.wgsl`, ported from AMD's FidelityFX SDK): the jittered scene as drawn, its motion and
//! its depth, upscaled and anti-aliased into a frame at the window's size, which RCAS then sharpens onto the target.
//!
//! The passes and what they keep between frames are the SDK's; the textures are made at the sizes in use and made anew when
//! either changes (the history starts afresh then).

use glam::Mat4;
use wgpu::util::DeviceExt;

use crate::Gpu;

/// What one frame gives the upscaler.
pub(crate) struct Frame<'a> {
    pub colour: &'a wgpu::TextureView,
    pub motion: &'a wgpu::TextureView,
    pub depth: &'a wgpu::TextureView,
    pub inverse_vp: Mat4,
    pub previous_vp: Mat4,
    pub near: f32,
    pub far: f32,
    /// The projection's jitter, in pixels of the scene as drawn (`jitter`).
    pub jitter: (f32, f32),
    /// Start the history afresh (another scene, or the first frame).
    pub reset: bool,
}

/// The jitter's phases for an upscale from `render` to `display` pixels across (the SDK's count: more the bigger the step, so
/// each output pixel is met by enough samples).
pub(crate) fn jitter_phases(render: u32, display: u32) -> u32 {
    ((8.0 * (display as f32 / render.max(1) as f32).powi(2)) as u32).max(1)
}

/// The projection's jitter for `frame`, in pixels: a Halton (2, 3) point in the pixel, its sequence as long as `jitter_phases`.
pub(crate) fn jitter(frame: u32, render: (u32, u32), display: (u32, u32)) -> (f32, f32) {
    let i = frame % jitter_phases(render.0, display.0) + 1;
    (crate::halton(i, 2) - 0.5, crate::halton(i, 3) - 0.5)
}

struct Pipelines {
    prepare_inputs: wgpu::ComputePipeline,
    farthest_depth_half: wgpu::ComputePipeline,
    shading_change_mip0: wgpu::ComputePipeline,
    shading_change_down: wgpu::ComputePipeline,
    shading_change: wgpu::ComputePipeline,
    prepare_reactivity: wgpu::ComputePipeline,
    luma_instability: wgpu::ComputePipeline,
    accumulate: wgpu::ComputePipeline,
}

struct Targets {
    render: (u32, u32),
    display: (u32, u32),
    input_format: wgpu::TextureFormat,
    /// The tone-mapped scene at its drawn size (what the client's bloom writes, when it is on).
    input: wgpu::TextureView,
    dilated_mv: wgpu::TextureView,
    dilated_depth: wgpu::TextureView,
    previous_depth: wgpu::Buffer,
    farthest: wgpu::TextureView,
    luma: [wgpu::TextureView; 2],
    farthest_half: wgpu::TextureView,
    shading_mips: [wgpu::TextureView; 3],
    shading: wgpu::TextureView,
    accumulation: [wgpu::TextureView; 2],
    masks: wgpu::TextureView,
    new_locks: wgpu::TextureView,
    luma_history: [wgpu::TextureView; 2],
    instability: wgpu::TextureView,
    history: [wgpu::TextureView; 2],
    /// Frames run since the textures were made (which of each pair is written: `frames % 2`).
    frames: u32,
    previous_jitter: (f32, f32),
}

pub(crate) struct Fsr3 {
    pipelines: Pipelines,
    sampler: wgpu::Sampler,
    targets: Option<Targets>,
}

/// The characters (marked in the motion buffer as moving of themselves) keep this much less of their history.
const REACTIVE: f32 = 0.5;

impl Fsr3 {
    /// The passes, when the device can run them: compute shaders, four storage textures a pass, the formats written as
    /// storage and r32float read and written (an OpenGL device may lack them; the caller then uses TAA).
    pub fn new(gpu: &crate::Gpu) -> Option<Fsr3> {
        let adapter = &gpu.adapter;
        let limits = gpu.device.limits();
        let storage = |format: wgpu::TextureFormat, flag: wgpu::TextureFormatFeatureFlags| adapter.get_texture_format_features(format).allowed_usages.contains(wgpu::TextureUsages::STORAGE_BINDING) && adapter.get_texture_format_features(format).flags.contains(flag);
        let able = adapter.get_downlevel_capabilities().flags.contains(wgpu::DownlevelFlags::COMPUTE_SHADERS)
            && limits.max_storage_textures_per_shader_stage >= 4
            && limits.max_storage_buffers_per_shader_stage >= 1
            && limits.max_compute_invocations_per_workgroup >= 64
            && storage(wgpu::TextureFormat::Rgba16Float, wgpu::TextureFormatFeatureFlags::STORAGE_WRITE_ONLY)
            && storage(wgpu::TextureFormat::Rgba8Unorm, wgpu::TextureFormatFeatureFlags::STORAGE_WRITE_ONLY)
            && storage(wgpu::TextureFormat::R32Float, wgpu::TextureFormatFeatureFlags::STORAGE_READ_WRITE);
        if !able {
            eprintln!("FSR 3 is not available on this graphics device (no compute shaders or storage textures): TAA instead");
            return None;
        }
        let scope = gpu.device.push_error_scope(wgpu::ErrorFilter::Validation);
        let fsr3 = Fsr3::build(&gpu.device);
        match pollster::block_on(scope.pop()) {
            None => Some(fsr3),
            Some(e) => {
                eprintln!("FSR 3 could not be set up on this graphics device, TAA instead: {e}");
                None
            }
        }
    }

    fn build(device: &wgpu::Device) -> Fsr3 {
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor { label: Some("fsr3"), source: wgpu::ShaderSource::Wgsl(include_str!("fsr3.wgsl").into()) });
        let pipeline = |entry: &'static str| device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor { label: Some(entry), layout: None, module: &module, entry_point: Some(entry), compilation_options: Default::default(), cache: None });
        let pipelines = Pipelines {
            prepare_inputs: pipeline("prepare_inputs"),
            farthest_depth_half: pipeline("farthest_depth_half"),
            shading_change_mip0: pipeline("shading_change_mip0"),
            shading_change_down: pipeline("shading_change_down"),
            shading_change: pipeline("shading_change_pass"),
            prepare_reactivity: pipeline("prepare_reactivity"),
            luma_instability: pipeline("luma_instability"),
            accumulate: pipeline("accumulate"),
        };
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor { label: Some("fsr3"), mag_filter: wgpu::FilterMode::Linear, min_filter: wgpu::FilterMode::Linear, ..Default::default() });
        Fsr3 { pipelines, sampler, targets: None }
    }

    /// The texture the client's bloom writes the tone-mapped scene into, for `run` to read (made for these sizes).
    pub fn input(&mut self, gpu: &Gpu, render: (u32, u32), display: (u32, u32), format: wgpu::TextureFormat) -> wgpu::TextureView {
        self.ensure(gpu, render, display, format);
        self.targets.as_ref().unwrap().input.clone()
    }

    fn ensure(&mut self, gpu: &Gpu, render: (u32, u32), display: (u32, u32), format: wgpu::TextureFormat) {
        if self.targets.as_ref().is_some_and(|t| t.render == render && t.display == display && t.input_format == format) {
            return;
        }
        let device = &gpu.device;
        let make = |label: &str, size: (u32, u32), format: wgpu::TextureFormat, usage: wgpu::TextureUsages| {
            device
                .create_texture(&wgpu::TextureDescriptor {
                    label: Some(label),
                    size: wgpu::Extent3d { width: size.0.max(1), height: size.1.max(1), depth_or_array_layers: 1 },
                    mip_level_count: 1,
                    sample_count: 1,
                    dimension: wgpu::TextureDimension::D2,
                    format,
                    usage,
                    view_formats: &[],
                })
                .create_view(&wgpu::TextureViewDescriptor::default())
        };
        let store = wgpu::TextureUsages::STORAGE_BINDING | wgpu::TextureUsages::TEXTURE_BINDING;
        let half = (render.0 / 2, render.1 / 2);
        let (f16, r32, u8) = (wgpu::TextureFormat::Rgba16Float, wgpu::TextureFormat::R32Float, wgpu::TextureFormat::Rgba8Unorm);
        self.targets = Some(Targets {
            render,
            display,
            input_format: format,
            input: make("fsr3 input", render, format, wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING),
            dilated_mv: make("fsr3 dilated motion", render, f16, store),
            dilated_depth: make("fsr3 dilated depth", render, r32, store),
            previous_depth: device.create_buffer(&wgpu::BufferDescriptor { label: Some("fsr3 previous depth"), size: (render.0.max(1) * render.1.max(1) * 4) as u64, usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false }),
            farthest: make("fsr3 farthest depth", render, r32, store),
            luma: [make("fsr3 luma 0", render, f16, store), make("fsr3 luma 1", render, f16, store)],
            farthest_half: make("fsr3 farthest depth half", half, f16, store),
            shading_mips: [make("fsr3 shading 0", half, f16, store), make("fsr3 shading 1", (half.0 / 2, half.1 / 2), f16, store), make("fsr3 shading 2", (half.0 / 4, half.1 / 4), f16, store)],
            shading: make("fsr3 shading change", half, u8, store),
            accumulation: [make("fsr3 accumulation 0", render, u8, store), make("fsr3 accumulation 1", render, u8, store)],
            masks: make("fsr3 reactive masks", render, u8, store),
            new_locks: make("fsr3 new locks", display, r32, store),
            luma_history: [make("fsr3 luma history 0", render, f16, store), make("fsr3 luma history 1", render, f16, store)],
            instability: make("fsr3 luma instability", render, f16, store),
            history: [make("fsr3 history 0", display, f16, store), make("fsr3 history 1", display, f16, store)],
            frames: 0,
            previous_jitter: (0.0, 0.0),
        });
    }

    /// Upscales `frame` (drawn at `render` pixels) to `display` pixels; returns the frame made (linear colour, for RCAS).
    pub fn run(&mut self, gpu: &Gpu, encoder: &mut wgpu::CommandEncoder, frame: &Frame, render: (u32, u32), display: (u32, u32), format: wgpu::TextureFormat) -> wgpu::TextureView {
        self.ensure(gpu, render, display, format);
        let t = self.targets.as_mut().unwrap();
        let reset = frame.reset || t.frames == 0;
        if reset {
            t.previous_jitter = frame.jitter;
        }
        // (FSR's device-to-view factors for a projection to depth 0..1, near at 0: view depth = e / (depth + q))
        let q = frame.far / (frame.near - frame.far);
        let mut params: Vec<f32> = Vec::with_capacity(48);
        params.extend_from_slice(&frame.inverse_vp.to_cols_array());
        params.extend_from_slice(&frame.previous_vp.to_cols_array());
        params.extend_from_slice(&[render.0 as f32, render.1 as f32, display.0 as f32, display.1 as f32]);
        params.extend_from_slice(&[-q, q * frame.near, 0.0, 0.0]);
        params.extend_from_slice(&[frame.jitter.0, frame.jitter.1, t.previous_jitter.0, t.previous_jitter.1]);
        params.extend_from_slice(&[if reset { 0.0 } else { t.frames as f32 }, jitter_phases(render.0, display.0) as f32, REACTIVE, if reset { 1.0 } else { 0.0 }]);
        let buffer = gpu.device.create_buffer_init(&wgpu::util::BufferInitDescriptor { label: Some("fsr3"), contents: bytemuck::cast_slice(&params), usage: wgpu::BufferUsages::UNIFORM });
        let (now, before) = ((t.frames % 2) as usize, 1 - (t.frames % 2) as usize);
        encoder.clear_buffer(&t.previous_depth, 0, None);
        use wgpu::BindingResource as R;
        let view = R::TextureView;
        let p = &self.pipelines;
        // (pipeline, whether it reads the parameters and the sampler, its textures, the pixels it covers)
        let passes: Vec<(&wgpu::ComputePipeline, bool, bool, Vec<(u32, R)>, (u32, u32))> = vec![
            (&p.prepare_inputs, true, false, vec![(2, view(frame.colour)), (3, view(frame.motion)), (4, view(frame.depth)), (5, view(&t.dilated_mv)), (7, view(&t.dilated_depth)), (9, t.previous_depth.as_entire_binding()), (10, view(&t.farthest)), (12, view(&t.luma[now]))], render),
            (&p.farthest_depth_half, true, false, vec![(11, view(&t.farthest)), (15, view(&t.farthest_half))], (render.0 / 2, render.1 / 2)),
            (&p.shading_change_mip0, true, false, vec![(6, view(&t.dilated_mv)), (13, view(&t.luma[now])), (14, view(&t.luma[before])), (17, view(&t.shading_mips[0]))], (render.0 / 2, render.1 / 2)),
            (&p.shading_change_down, false, false, vec![(17, view(&t.shading_mips[1])), (18, view(&t.shading_mips[0]))], (render.0 / 4, render.1 / 4)),
            (&p.shading_change_down, false, false, vec![(17, view(&t.shading_mips[2])), (18, view(&t.shading_mips[1]))], (render.0 / 8, render.1 / 8)),
            (&p.shading_change, true, true, vec![(19, view(&t.shading_mips[0])), (20, view(&t.shading_mips[1])), (21, view(&t.shading_mips[2])), (22, view(&t.shading))], (render.0 / 2, render.1 / 2)),
            (
                &p.prepare_reactivity,
                true,
                true,
                vec![(3, view(frame.motion)), (6, view(&t.dilated_mv)), (8, view(&t.dilated_depth)), (9, t.previous_depth.as_entire_binding()), (13, view(&t.luma[now])), (23, view(&t.shading)), (24, view(&t.accumulation[now])), (25, view(&t.accumulation[before])), (26, view(&t.masks)), (28, view(&t.new_locks))],
                render,
            ),
            (&p.luma_instability, true, true, vec![(6, view(&t.dilated_mv)), (13, view(&t.luma[now])), (27, view(&t.masks)), (30, view(&t.luma_history[now])), (31, view(&t.luma_history[before])), (32, view(&t.instability))], render),
            (
                &p.accumulate,
                true,
                true,
                vec![(2, view(frame.colour)), (6, view(&t.dilated_mv)), (16, view(&t.farthest_half)), (27, view(&t.masks)), (29, view(&t.new_locks)), (33, view(&t.instability)), (34, view(&t.history[now])), (35, view(&t.history[before]))],
                display,
            ),
        ];
        let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor { label: Some("fsr3"), timestamp_writes: None });
        for (pipeline, reads_params, samples, entries, size) in passes {
            let layout = pipeline.get_bind_group_layout(0);
            let mut used: Vec<wgpu::BindGroupEntry> = Vec::with_capacity(entries.len() + 2);
            if reads_params {
                used.push(wgpu::BindGroupEntry { binding: 0, resource: buffer.as_entire_binding() });
            }
            if samples {
                used.push(wgpu::BindGroupEntry { binding: 1, resource: R::Sampler(&self.sampler) });
            }
            used.extend(entries.into_iter().map(|(binding, resource)| wgpu::BindGroupEntry { binding, resource }));
            let bind = gpu.device.create_bind_group(&wgpu::BindGroupDescriptor { label: Some("fsr3"), layout: &layout, entries: &used });
            pass.set_pipeline(pipeline);
            pass.set_bind_group(0, &bind, &[]);
            pass.dispatch_workgroups(size.0.max(1).div_ceil(8), size.1.max(1).div_ceil(8), 1);
        }
        drop(pass);
        let out = t.history[now].clone();
        t.previous_jitter = frame.jitter;
        t.frames = t.frames.wrapping_add(1).max(1);
        out
    }
}
