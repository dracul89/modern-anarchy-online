//! A colour filter over the finished picture, the world and the interface alike, for players who do not tell some
//! colours apart (the client's own; the original has nothing of the kind).
//!
//! It is the usual correction for colour blindness ("daltonization"): what an eye of the kind does not see of a colour
//! (the colour less what that eye makes of it, [`seen`]) is moved into the colours it does see. For the red-weak and
//! green-weak eye the lost red goes into green and blue, so a red and a green that looked the same become a pinker
//! and a darker, yellower one; for the blue-weak eye the lost blue goes into red, so blue turns to violet and parts
//! from green. Greys stay as they are. All of it is one matrix in linear light ([`matrix`]), so the pass is a
//! multiplication for every pixel ([`ColourFilter`], `colourfilter.wgsl`).
//!
//! The frame is drawn into the filter's own picture ([`ColourFilter::target`]) in place of the window's, and the
//! filter draws that into the window ([`ColourFilter::apply`]). With the filter off none of this is made or run.

use crate::Gpu;

/// Which colours the player does not tell apart.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum ColourVision {
    /// No filter.
    #[default]
    Usual,
    /// Red-weak (protanopia, protanomaly).
    Protan,
    /// Green-weak (deuteranopia, deuteranomaly): the commonest.
    Deutan,
    /// Blue-weak (tritanopia).
    Tritan,
}

impl ColourVision {
    pub const ALL: [ColourVision; 4] = [ColourVision::Usual, ColourVision::Protan, ColourVision::Deutan, ColourVision::Tritan];

    /// The kind a settings word names.
    pub fn named(word: &str) -> Option<ColourVision> {
        match word.trim().to_ascii_lowercase().as_str() {
            "off" | "none" | "usual" | "no" | "false" | "0" => Some(ColourVision::Usual),
            "protan" | "protanopia" | "protanomaly" | "red" | "red-weak" => Some(ColourVision::Protan),
            "deutan" | "deuteranopia" | "deuteranomaly" | "green" | "green-weak" => Some(ColourVision::Deutan),
            "tritan" | "tritanopia" | "tritanomaly" | "blue" | "blue-weak" => Some(ColourVision::Tritan),
            _ => None,
        }
    }

    /// The settings file's word.
    pub fn word(self) -> &'static str {
        match self {
            ColourVision::Usual => "off",
            ColourVision::Protan => "protan",
            ColourVision::Deutan => "deutan",
            ColourVision::Tritan => "tritan",
        }
    }

    /// The name the settings show.
    pub fn label(self) -> &'static str {
        match self {
            ColourVision::Usual => "Off",
            ColourVision::Protan => "Red-weak (protan)",
            ColourVision::Deutan => "Green-weak (deutan)",
            ColourVision::Tritan => "Blue-weak (tritan)",
        }
    }
}

type M3 = [[f32; 3]; 3];

const IDENTITY: M3 = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];

fn mul(a: &M3, b: &M3) -> M3 {
    let mut out = [[0.0; 3]; 3];
    for (i, row) in out.iter_mut().enumerate() {
        for (j, cell) in row.iter_mut().enumerate() {
            *cell = (0..3).map(|k| a[i][k] * b[k][j]).sum();
        }
    }
    out
}

/// What an eye of the kind makes of a colour, as a matrix on linear red, green and blue: the matrices Machado,
/// Oliveira and Fernandes published for an eye wholly without the cone (2009, their severity 1.0). Each row adds up
/// to 1, so a grey is seen as it is.
pub fn seen(kind: ColourVision) -> M3 {
    match kind {
        ColourVision::Usual => IDENTITY,
        ColourVision::Protan => [[0.152286, 1.052583, -0.204868], [0.114503, 0.786281, 0.099216], [-0.003882, -0.048116, 1.051998]],
        ColourVision::Deutan => [[0.367322, 0.860646, -0.227968], [0.280085, 0.672501, 0.047413], [-0.011820, 0.042940, 0.968881]],
        ColourVision::Tritan => [[1.255528, -0.076749, -0.178779], [-0.078411, 0.930809, 0.147602], [0.004733, 0.691367, 0.303900]],
    }
}

/// The filter's matrix on linear red, green and blue (its rows give the new red, green and blue): the colour, and
/// `strength` (0 none to 1 all) of what the eye loses of it moved into the colours it sees.
pub fn matrix(kind: ColourVision, strength: f32) -> M3 {
    let moved: M3 = match kind {
        ColourVision::Usual => return IDENTITY,
        // (the lost red goes into green and blue)
        ColourVision::Protan | ColourVision::Deutan => [[0.0, 0.0, 0.0], [0.7, 1.0, 0.0], [0.7, 0.0, 1.0]],
        // (the lost blue goes into red: into red and green alike it would only change how bright the colour is,
        // along the very blue-yellow line that eye does not see)
        ColourVision::Tritan => [[1.0, 0.0, 0.7], [0.0, 1.0, 0.0], [0.0, 0.0, 0.0]],
    };
    let seen = seen(kind);
    let mut lost = IDENTITY;
    for i in 0..3 {
        for j in 0..3 {
            lost[i][j] -= seen[i][j];
        }
    }
    let add = mul(&moved, &lost);
    let strength = strength.clamp(0.0, 1.0);
    let mut out = IDENTITY;
    for i in 0..3 {
        for j in 0..3 {
            out[i][j] += strength * add[i][j];
        }
    }
    out
}

/// A colour (linear, 0 to 1) through a matrix, kept in 0 to 1: what the pass does to a pixel.
pub fn filtered(m: &M3, c: [f32; 3]) -> [f32; 3] {
    [0, 1, 2].map(|i| (m[i][0] * c[0] + m[i][1] * c[1] + m[i][2] * c[2]).clamp(0.0, 1.0))
}

/// The pass: its pipeline, its matrix's buffer, and the picture the frame is drawn into.
pub struct ColourFilter {
    format: wgpu::TextureFormat,
    pipeline: wgpu::RenderPipeline,
    layout: wgpu::BindGroupLayout,
    uniform: wgpu::Buffer,
    /// The picture's size, its texture and view, and the pass's bind group over it.
    picture: Option<((u32, u32), wgpu::Texture, wgpu::TextureView, wgpu::BindGroup)>,
}

impl ColourFilter {
    /// The pass for pictures of `format` (the window's).
    pub fn new(gpu: &Gpu, format: wgpu::TextureFormat) -> ColourFilter {
        let device = &gpu.device;
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor { label: Some("colour filter"), source: wgpu::ShaderSource::Wgsl(include_str!("colourfilter.wgsl").into()) });
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("colour filter"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture { sample_type: wgpu::TextureSampleType::Float { filterable: false }, view_dimension: wgpu::TextureViewDimension::D2, multisampled: false },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry { binding: 1, visibility: wgpu::ShaderStages::FRAGMENT, ty: wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Uniform, has_dynamic_offset: false, min_binding_size: None }, count: None },
            ],
        });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor { label: Some("colour filter"), bind_group_layouts: &[Some(&layout)], immediate_size: 0 });
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("colour filter"),
            layout: Some(&pipeline_layout),
            vertex: wgpu::VertexState { module: &shader, entry_point: Some("vs_filter"), compilation_options: Default::default(), buffers: &[] },
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            fragment: Some(wgpu::FragmentState { module: &shader, entry_point: Some("fs_filter"), compilation_options: Default::default(), targets: &[Some(wgpu::ColorTargetState { format, blend: None, write_mask: wgpu::ColorWrites::ALL })] }),
            multiview_mask: None,
            cache: None,
        });
        let uniform = device.create_buffer(&wgpu::BufferDescriptor { label: Some("colour filter"), size: 64, usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false });
        ColourFilter { format, pipeline, layout, uniform, picture: None }
    }

    /// The picture to draw the frame into in place of the window's, of the window's size and format (made anew when
    /// the size changes).
    pub fn target(&mut self, gpu: &Gpu, size: (u32, u32)) -> wgpu::TextureView {
        if let Some((s, _, view, _)) = &self.picture {
            if *s == size {
                return view.clone();
            }
        }
        let texture = gpu.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("colour filter"),
            size: wgpu::Extent3d { width: size.0.max(1), height: size.1.max(1), depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: self.format,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
        let bind = gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("colour filter"),
            layout: &self.layout,
            entries: &[wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(&view) }, wgpu::BindGroupEntry { binding: 1, resource: self.uniform.as_entire_binding() }],
        });
        self.picture = Some((size, texture, view.clone(), bind));
        view
    }

    /// The picture ([`ColourFilter::target`]) drawn into `to` through `matrix` ([`matrix`]). Nothing without a picture.
    pub fn apply(&self, gpu: &Gpu, matrix: &M3, to: &wgpu::TextureView) {
        let Some((_, _, _, bind)) = &self.picture else { return };
        let mut words = [0.0f32; 16];
        for (i, row) in matrix.iter().enumerate() {
            words[i * 4..i * 4 + 3].copy_from_slice(row);
        }
        words[12] = if self.format.is_srgb() { 0.0 } else { 1.0 };
        let bytes: Vec<u8> = words.iter().flat_map(|w| w.to_le_bytes()).collect();
        gpu.queue.write_buffer(&self.uniform, 0, &bytes);
        let mut encoder = gpu.device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("colour filter"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment { view: to, depth_slice: None, resolve_target: None, ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color::BLACK), store: wgpu::StoreOp::Store } })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            pass.set_pipeline(&self.pipeline);
            pass.set_bind_group(0, bind, &[]);
            pass.draw(0..3, 0..1);
        }
        gpu.queue.submit(Some(encoder.finish()));
    }
}

/// An image (`width` by `height`, four bytes a pixel: red, green, blue as the screen has them, and alpha) through the
/// filter's pass on the card: for the pictures made without a window, and to check the pass against [`filtered`].
pub fn filter_image(gpu: &Gpu, pixels: &[u8], width: u32, height: u32, matrix: &M3) -> Vec<u8> {
    let format = wgpu::TextureFormat::Rgba8UnormSrgb;
    let extent = wgpu::Extent3d { width, height, depth_or_array_layers: 1 };
    let mut filter = ColourFilter::new(gpu, format);
    let _ = filter.target(gpu, (width, height));
    let Some((_, texture, _, _)) = &filter.picture else { return pixels.to_vec() };
    gpu.queue.write_texture(
        wgpu::TexelCopyTextureInfo { texture, mip_level: 0, origin: wgpu::Origin3d::ZERO, aspect: wgpu::TextureAspect::All },
        pixels,
        wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(width * 4), rows_per_image: Some(height) },
        extent,
    );
    let out = gpu.device.create_texture(&wgpu::TextureDescriptor {
        label: Some("filtered image"),
        size: extent,
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
        view_formats: &[],
    });
    filter.apply(gpu, matrix, &out.create_view(&wgpu::TextureViewDescriptor::default()));
    let row = (width * 4).next_multiple_of(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT);
    let buffer = gpu.device.create_buffer(&wgpu::BufferDescriptor { label: None, size: (row * height) as u64, usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ, mapped_at_creation: false });
    let mut encoder = gpu.device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
    encoder.copy_texture_to_buffer(
        wgpu::TexelCopyTextureInfo { texture: &out, mip_level: 0, origin: wgpu::Origin3d::ZERO, aspect: wgpu::TextureAspect::All },
        wgpu::TexelCopyBufferInfo { buffer: &buffer, layout: wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(row), rows_per_image: Some(height) } },
        extent,
    );
    gpu.queue.submit(Some(encoder.finish()));
    let slice = buffer.slice(..);
    slice.map_async(wgpu::MapMode::Read, |_| {});
    let _ = gpu.device.poll(wgpu::PollType::wait_indefinitely());
    let data = slice.get_mapped_range().expect("the mapped image");
    let mut image = Vec::with_capacity((width * height * 4) as usize);
    for y in 0..height as usize {
        image.extend_from_slice(&data[y * row as usize..y * row as usize + width as usize * 4]);
    }
    image
}

#[cfg(test)]
mod tests {
    use super::*;

    fn near(a: [f32; 3], b: [f32; 3], by: f32) -> bool {
        (0..3).all(|i| (a[i] - b[i]).abs() <= by)
    }

    #[test]
    fn greys_stay_and_no_strength_is_no_filter() {
        for kind in ColourVision::ALL {
            let m = matrix(kind, 1.0);
            for grey in [0.0, 0.2, 0.5, 1.0] {
                assert!(near(filtered(&m, [grey; 3]), [grey; 3], 2e-3), "{kind:?} {grey}: {:?}", filtered(&m, [grey; 3]));
            }
            assert_eq!(matrix(kind, 0.0), IDENTITY);
        }
        assert_eq!(matrix(ColourVision::Usual, 1.0), IDENTITY);
    }

    /// How far apart an eye of the kind sees two colours.
    fn apart(kind: ColourVision, a: [f32; 3], b: [f32; 3]) -> f32 {
        let (a, b) = (filtered(&seen(kind), a), filtered(&seen(kind), b));
        (0..3).map(|i| (a[i] - b[i]).powi(2)).sum::<f32>().sqrt()
    }

    /// Colours an eye of the kind takes for nearly the same are plainly apart to it once filtered: a red and a green
    /// for the red-weak and the green-weak eye, a blue and a green for the blue-weak.
    #[test]
    fn colours_an_eye_confuses_come_apart() {
        let (red, green, blue) = ([0.8, 0.1, 0.1], [0.1, 0.5, 0.1], [0.1, 0.1, 0.8]);
        for (kind, a, b) in [(ColourVision::Protan, red, green), (ColourVision::Deutan, red, green), (ColourVision::Tritan, blue, green)] {
            let m = matrix(kind, 1.0);
            let (before, after) = (apart(kind, a, b), apart(kind, filtered(&m, a), filtered(&m, b)));
            assert!(after > before + 0.15 && after > 0.4, "{kind:?}: {before} to {after}");
            // (half the strength moves a colour half as far)
            let (full, half) = (filtered(&m, a), filtered(&matrix(kind, 0.5), a));
            assert!(near(half, [0, 1, 2].map(|i| (a[i] + full[i]) / 2.0), 2e-3), "{kind:?}: {half:?}");
        }
        // (the red-weak and green-weak filters leave red as it is and give it blue; the blue-weak one leaves blue)
        let r = filtered(&matrix(ColourVision::Deutan, 1.0), red);
        assert!((r[0] - red[0]).abs() < 1e-5 && r[2] > red[2] + 0.2);
        let b = filtered(&matrix(ColourVision::Tritan, 1.0), blue);
        assert!((b[2] - blue[2]).abs() < 1e-5 && b[0] > blue[0] + 0.3);
    }

    #[test]
    fn the_kinds_have_their_words() {
        for kind in ColourVision::ALL {
            assert_eq!(ColourVision::named(kind.word()), Some(kind));
        }
        assert_eq!(ColourVision::named("Deuteranopia"), Some(ColourVision::Deutan));
        assert_eq!(ColourVision::named("purple"), None);
    }
}
