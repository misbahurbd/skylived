//! Draws the scene. Three speeds of work keep it light:
//!   now and then  the forest is relit, when light, wetness or snow changed enough to see
//!   twice a second  clouds and sun shafts, small, and blended so they drift smoothly
//!   every frame   one full-screen pass, plus the drops when it rains
use crate::{glass::{Dab, Glass}, scene::{self, Facts, Pack}, weather::World};
use bytemuck::{Pod, Zeroable};
use std::sync::{atomic::{AtomicBool, Ordering}, Arc};
use wgpu::*;

/// Linux has its own look and lighter drawing. The Mac keeps the ones it was released with until these have been seen on a Mac.
pub const NEW_LOOK: bool = cfg!(target_os = "linux");
macro_rules! shader { ($n:literal) => { if NEW_LOOK { include_str!(concat!("shaders/linux/", $n, ".wgsl")) } else { include_str!(concat!("shaders/", $n, ".wgsl")) } } }

type V4 = [f32; 4];
#[repr(C)] #[derive(Clone, Copy, Pod, Zeroable)]
struct Globals {
    res: V4, map: V4, sun: V4, moon: V4, moonl: V4, zen: V4, hor: V4, sunc: V4, amb: V4, fogc: V4, grey: V4, moonc: V4,
    misc: V4, time: V4, water: V4, cur: V4, meteor: V4, extra: V4, clock: V4, wisp: V4, wispc: V4, rip: [V4; 8], fly: [V4; 14], leaf: [V4; 14], dials: [V4; 6], skip: V4,
}
const HDR: TextureFormat = TextureFormat::Rgba16Float;

/// Shared by all screens.
pub struct Gpu {
    pub device: Device, pub queue: Queue, pub facts: Facts, skip: u32, screens: Vec<(u32, u32)>, direct: bool,
    lit_format: TextureFormat, tex: Vec<TextureView>, shared: Vec<TextureView>, img: (u32, u32),
    clamp: Sampler, repeat: Sampler, l0: BindGroupLayout, lg0: BindGroupLayout, lg1: BindGroupLayout,
    p_sky: RenderPipeline, p_bake: RenderPipeline, p_shaft: RenderPipeline, p_scene: RenderPipeline,
    p_drop: RenderPipeline, p_wipe: RenderPipeline, p_dry: RenderPipeline, p_copy: RenderPipeline,
    l_bake: BindGroupLayout, l_shaft: BindGroupLayout, l_scene: BindGroupLayout,
}
/// A buffer the processor writes straight into. Without it every frame needs one more job on the graphics chip, just to copy a few numbers.
struct Slot { buf: Buffer, bind: BindGroup, free: Arc<AtomicBool> }
/// One screen.
pub struct View {
    slots: Vec<Slot>,
    size: (u32, u32), glass_size: (u32, u32),
    ub: Buffer, ub_small: Buffer, ub_shaft: Buffer, ub_bake: Buffer, ub_low: Buffer,
    b0: BindGroup, b_small: BindGroup, b_shaft: BindGroup, b_bake: BindGroup, b_low: BindGroup, bake_tex: BindGroup,
    sky: [TextureView; 2], shaft: TextureView, lit: TextureView, low: TextureView, bake_size: (u32, u32),
    mist: TextureView, glass_v: TextureView, scene_b: [BindGroup; 2], shaft_b: [BindGroup; 2],
    g_ub: Buffer, g0: BindGroup, g_copy: BindGroup, dabs: Buffer, glass: Glass, mist_fresh: bool,
    cur: usize, sky_age: f32, sky_span: f32, sky_ready: u8, bake_sig: Vec<f32>, bake_age: f32,
    pub bakes: u64, pub skies: u64, pub glass_on: bool,
    /// for tests: move the drops but draw nothing else
    pub drops_only: bool,
}
const DABS: u64 = 1400;

fn ss(a: f32, b: f32, x: f32) -> f32 { let t = ((x - a) / (b - a)).clamp(0.0, 1.0); t * t * (3.0 - 2.0 * t) }
fn mix(a: f32, b: f32, t: f32) -> f32 { a + (b - a) * t }
type C = [f32; 3];
fn mul(a: C, k: f32) -> C { a.map(|x| x * k) }
fn add(a: C, b: C) -> C { [a[0] + b[0], a[1] + b[1], a[2] + b[2]] }
fn lerp(a: C, b: C, t: f32) -> C { [mix(a[0], b[0], t), mix(a[1], b[1], t), mix(a[2], b[2], t)] }
fn w(c: C, a: f32) -> V4 { [c[0], c[1], c[2], a] }
fn hs(a: f32, b: f32) -> f32 { let x = (a * 127.1 + b * 311.7).sin() * 43758.547; x - x.floor() }

/// Cover-fit of the picture on a screen: scale and offset, y up.
fn fit(f: &Facts, size: (u32, u32)) -> V4 {
    let a = size.0 as f32 / size.1 as f32; let pa = f.aspect; let z = 0.985; let (mut x, mut y) = (z, z);
    if a > pa { y *= pa / a } else { x *= a / pa }
    [x, y, (1.0 - x) * 0.5, (1.0 - y) * f.base]
}
/// How many of the finest picture levels no screen would ever read, 0 or 1. Leaving one out saves three quarters of that picture's memory and changes nothing.
fn unread(pack: &Pack, screens: &[(u32, u32)]) -> u32 {
    let halves = pack.tex.iter().take(2).all(|t| t.kind != scene::RG8_3D && t.mips > 5 && t.w % 8 == 0 && t.h % 8 == 0);
    (NEW_LOOK && halves && !screens.is_empty() && screens.iter().all(|s| pack.tex[0].w as f32 * fit(&pack.card.facts, *s)[0] / s.0 as f32 >= 2.0)) as u32
}
/// `skip` leaves out the finest level of the first two pictures, the colour and the map.
fn upload(device: &Device, queue: &Queue, pack: &Pack, skip: u32) -> Vec<TextureView> {
    pack.tex.iter().enumerate().map(|(i, t)| {
        let cut = if skip > 0 && i < 2 { t.w as usize * t.h as usize } else { 0 }; // BC7 takes one byte a pixel
        let t = if cut > 0 { &scene::Tex { w: t.w / 2, h: t.h / 2, d: t.d, mips: t.mips - 1, kind: t.kind, data: &t.data[cut..] } } else { t };
        let (format, dim, vd) = match t.kind {
            scene::BC7 => (TextureFormat::Bc7RgbaUnorm, TextureDimension::D2, TextureViewDimension::D2),
            scene::BC7_SRGB => (TextureFormat::Bc7RgbaUnormSrgb, TextureDimension::D2, TextureViewDimension::D2),
            _ => (TextureFormat::Rg8Unorm, TextureDimension::D3, TextureViewDimension::D3) };
        let size = Extent3d { width: t.w, height: t.h, depth_or_array_layers: t.d };
        if !NEW_LOOK { return util::DeviceExt::create_texture_with_data(device, queue, &TextureDescriptor { label: None, size, mip_level_count: t.mips, sample_count: 1, dimension: dim, format, usage: TextureUsages::TEXTURE_BINDING, view_formats: &[] }, util::TextureDataOrder::LayerMajor, t.data)
            .create_view(&TextureViewDescriptor { dimension: Some(vd), ..Default::default() }); }
        let tex = device.create_texture(&TextureDescriptor { label: None, size, mip_level_count: t.mips, sample_count: 1, dimension: dim, format, usage: TextureUsages::TEXTURE_BINDING | TextureUsages::COPY_DST, view_formats: &[] });
        // in strips, because the graphics library keeps the space of the largest upload for good
        let (block, bytes) = if t.kind == scene::RG8_3D { (1, 2) } else { (4, 16) }; let (mut at, mut sent) = (0usize, 0usize);
        for m in 0..t.mips { let (w, h) = ((t.w >> m).max(1).div_ceil(block), (t.h >> m).max(1).div_ceil(block)); let row = w * bytes; let step = if t.d > 1 { h } else { ((1 << 20) / row).max(1) };
            for y in (0..h).step_by(step as usize) { let n = step.min(h - y); let len = (row * n * t.d) as usize;
                queue.write_texture(TexelCopyTextureInfo { texture: &tex, mip_level: m, origin: Origin3d { x: 0, y: y * block, z: 0 }, aspect: TextureAspect::All }, &t.data[at..at + len], TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(row), rows_per_image: Some(n) }, Extent3d { width: w * block, height: n * block, depth_or_array_layers: t.d });
                at += len; sent += len; if sent >= 4 << 20 { sent = 0; queue.submit([]); let _ = device.poll(PollType::Wait); } } }
        queue.submit([]); let _ = device.poll(PollType::Wait);
        tex.create_view(&TextureViewDescriptor { dimension: Some(vd), ..Default::default() })
    }).collect()
}

impl Gpu {
    /// `out` is the format of the surface to draw on; it must not be an sRGB one.
    pub fn new(adapter: &Adapter, shared: &Pack, pack: &Pack, out: TextureFormat) -> Result<Gpu, String> { Self::sized(adapter, shared, pack, out, &[]) }
    /// Like `new`, but keeps only the detail these screens can show. Call `set_screens` when they change.
    pub fn sized(adapter: &Adapter, shared: &Pack, pack: &Pack, out: TextureFormat, screens: &[(u32, u32)]) -> Result<Gpu, String> {
        let have = adapter.features();
        if !have.contains(Features::TEXTURE_COMPRESSION_BC) { return Err("This graphics chip can't read the wallpaper's textures.".into()); }
        let feat = Features::TEXTURE_COMPRESSION_BC | (have & Features::RG11B10UFLOAT_RENDERABLE) | (if NEW_LOOK { have & Features::MAPPABLE_PRIMARY_BUFFERS } else { Features::empty() });
        let (device, queue) = pollster::block_on(adapter.request_device(&DeviceDescriptor {
            label: None, required_features: feat, required_limits: Limits { max_texture_dimension_2d: 8192, ..Limits::downlevel_defaults() }.using_resolution(adapter.limits()),
            memory_hints: MemoryHints::MemoryUsage, trace: Trace::Off })).map_err(|e| e.to_string())?;
        let lit_format = if feat.contains(Features::RG11B10UFLOAT_RENDERABLE) { TextureFormat::Rg11b10Ufloat } else { HDR };
        let samp = |m: AddressMode| device.create_sampler(&SamplerDescriptor { address_mode_u: m, address_mode_v: m, address_mode_w: m,
            mag_filter: FilterMode::Linear, min_filter: FilterMode::Linear, mipmap_filter: FilterMode::Linear, ..Default::default() });
        let (clamp, repeat) = (samp(AddressMode::ClampToEdge), samp(AddressMode::Repeat));
        let t_entry = |b: u32, d: TextureViewDimension| BindGroupLayoutEntry { binding: b, visibility: ShaderStages::FRAGMENT, count: None,
            ty: BindingType::Texture { sample_type: TextureSampleType::Float { filterable: true }, view_dimension: d, multisampled: false } };
        let s_entry = |b: u32| BindGroupLayoutEntry { binding: b, visibility: ShaderStages::FRAGMENT, ty: BindingType::Sampler(SamplerBindingType::Filtering), count: None };
        let u_entry = |vis| BindGroupLayoutEntry { binding: 0, visibility: vis, count: None, ty: BindingType::Buffer { ty: BufferBindingType::Uniform, has_dynamic_offset: false, min_binding_size: None } };
        let layout = |e: &[BindGroupLayoutEntry]| device.create_bind_group_layout(&BindGroupLayoutDescriptor { label: None, entries: e });
        let l0 = layout(&[u_entry(ShaderStages::FRAGMENT), s_entry(1), s_entry(2), t_entry(3, TextureViewDimension::D3)]);
        let two = |n: u32| layout(&(0..n).map(|i| t_entry(i, TextureViewDimension::D2)).collect::<Vec<_>>());
        let (l_bake, l_shaft, l_scene, lg1) = (two(3), two(2), two(10), two(1));
        let lg0 = layout(&[u_entry(ShaderStages::VERTEX_FRAGMENT)]);
        let common = shader!("common");
        let module = |s: &str| device.create_shader_module(ShaderModuleDescriptor { label: None, source: ShaderSource::Wgsl(format!("{common}\n{s}").into()) });
        let pl = |g: &[&BindGroupLayout]| device.create_pipeline_layout(&PipelineLayoutDescriptor { label: None, bind_group_layouts: g, push_constant_ranges: &[] });
        let pipe = |m: &ShaderModule, lay: &PipelineLayout, vs: &str, fs: &str, f: TextureFormat, blend: Option<BlendState>, dabs: bool| {
            let attrs = vertex_attr_array![0 => Float32x4];
            let vb = [VertexBufferLayout { array_stride: 16, step_mode: VertexStepMode::Instance, attributes: &attrs }];
            device.create_render_pipeline(&RenderPipelineDescriptor { label: Some(fs), layout: Some(lay), depth_stencil: None, multisample: Default::default(), multiview: None, cache: None,
                vertex: VertexState { module: m, entry_point: Some(vs), compilation_options: Default::default(), buffers: if dabs { &vb } else { &[] } },
                primitive: PrimitiveState { topology: if dabs { PrimitiveTopology::TriangleStrip } else { PrimitiveTopology::TriangleList }, ..Default::default() },
                fragment: Some(FragmentState { module: m, entry_point: Some(fs), compilation_options: Default::default(), targets: &[Some(ColorTargetState { format: f, blend, write_mask: ColorWrites::ALL })] }) }) };
        let p_sky = pipe(&module(shader!("sky")), &pl(&[&l0]), "vs", "fs", HDR, None, false);
        let p_bake = pipe(&module(shader!("bake")), &pl(&[&l0, &l_bake]), "vs", "fs", lit_format, None, false);
        let p_shaft = pipe(&module(shader!("shaft")), &pl(&[&l0, &l_shaft]), "vs", "fs", TextureFormat::R8Unorm, None, false);
        let p_scene = pipe(&module(shader!("scene")), &pl(&[&l0, &l_scene]), "vs", "fs", out, None, false);
        let gm = device.create_shader_module(ShaderModuleDescriptor { label: None, source: ShaderSource::Wgsl(shader!("glass").into()) });
        let (gl0, gl1) = (pl(&[&lg0]), pl(&[&lg0, &lg1]));
        let over = BlendState::PREMULTIPLIED_ALPHA_BLENDING;
        let cut = { let c = BlendComponent { src_factor: BlendFactor::Zero, dst_factor: BlendFactor::OneMinusSrcAlpha, operation: BlendOperation::Add }; BlendState { color: c, alpha: c } };
        let r8 = TextureFormat::Rgba8Unorm;
        let p_drop = pipe(&gm, &gl0, "vs", "drop", r8, Some(over), true);
        let p_wipe = pipe(&gm, &gl0, "vs", "wipe", r8, Some(cut), true);
        let p_dry = pipe(&gm, &gl0, "full", "dry", r8, Some(cut), false);
        let p_copy = pipe(&gm, &gl1, "full", "copy", r8, None, false);
        let skip = unread(pack, screens); let (tex, shared) = (upload(&device, &queue, pack, skip), upload(&device, &queue, shared, 0));
        queue.submit([]); if NEW_LOOK { let _ = device.poll(PollType::Wait); } // done uploading, so its memory can go
        Ok(Gpu { skip, screens: screens.to_vec(), direct: feat.contains(Features::MAPPABLE_PRIMARY_BUFFERS), img: (pack.tex[0].w >> skip, pack.tex[0].h >> skip), facts: pack.card.facts, shared, device, queue, lit_format, tex, clamp, repeat, l0, lg0, lg1, p_sky, p_bake, p_shaft, p_scene, p_drop, p_wipe, p_dry, p_copy, l_bake, l_shaft, l_scene })
    }
    /// Swaps the wallpaper. Views made before this still show the old one; make new ones.
    pub fn set_scene(&mut self, pack: &Pack) {
        self.skip = unread(pack, &self.screens); self.tex = upload(&self.device, &self.queue, pack, self.skip); self.queue.submit([]);
        self.img = (pack.tex[0].w >> self.skip, pack.tex[0].h >> self.skip); self.facts = pack.card.facts;
    }
    /// Tells which screens there are now. True when the scene must be set again because they need more or less detail.
    pub fn set_screens(&mut self, pack: &Pack, screens: &[(u32, u32)]) -> bool { self.screens = screens.to_vec(); unread(pack, screens) != self.skip }
    fn target(&self, s: (u32, u32), f: TextureFormat) -> TextureView {
        self.device.create_texture(&TextureDescriptor { label: None, size: Extent3d { width: s.0.max(1), height: s.1.max(1), depth_or_array_layers: 1 }, mip_level_count: 1, sample_count: 1, dimension: TextureDimension::D2, format: f, usage: TextureUsages::RENDER_ATTACHMENT | TextureUsages::TEXTURE_BINDING, view_formats: &[] }).create_view(&Default::default())
    }
    fn binds(&self, l: &BindGroupLayout, v: &[&TextureView]) -> BindGroup {
        self.device.create_bind_group(&BindGroupDescriptor { label: None, layout: l, entries: &v.iter().enumerate().map(|(i, t)| BindGroupEntry { binding: i as u32, resource: BindingResource::TextureView(t) }).collect::<Vec<_>>() })
    }
    /// Cover-fit of the picture on a screen: scale and offset, y up.
    pub fn map(&self, size: (u32, u32)) -> V4 { fit(&self.facts, size) }
    /// From screen position (0..1, y down) to scene units.
    pub fn to_scene(&self, size: (u32, u32), u: [f32; 2]) -> [f32; 2] {
        let m = self.map(size); [((u[0] * m[0] + m[2]) - 0.5) * self.facts.aspect, (1.0 - u[1]) * m[1] + m[3]]
    }
    pub fn view(&self, size: (u32, u32)) -> View {
        let d = &self.device; let m = self.map(size);
        let ubuf = |n: u64| d.create_buffer(&BufferDescriptor { label: None, size: n, usage: BufferUsages::UNIFORM | BufferUsages::COPY_DST, mapped_at_creation: false });
        let n = std::mem::size_of::<Globals>() as u64;
        let b0 = |u: &Buffer| d.create_bind_group(&BindGroupDescriptor { label: None, layout: &self.l0, entries: &[
            BindGroupEntry { binding: 0, resource: u.as_entire_binding() }, BindGroupEntry { binding: 1, resource: BindingResource::Sampler(&self.clamp) },
            BindGroupEntry { binding: 2, resource: BindingResource::Sampler(&self.repeat) }, BindGroupEntry { binding: 3, resource: BindingResource::TextureView(&self.shared[0]) }] });
        let (ub, ub_small, ub_shaft, ub_bake, ub_low, g_ub) = (ubuf(n), ubuf(n), ubuf(n), ubuf(n), ubuf(n), ubuf(16));
        let asp = size.1 as f32 / size.0 as f32;
        let sky_size = (1344, (1344.0 * asp) as u32); let sh_size = (256, (256.0 * asp) as u32);
        // the relit forest is no larger than the screen can show
        let bw = ((size.0 as f32 / m[0]) as u32).min(self.img.0); let bake_size = (bw, (bw as f32 * self.img.1 as f32 / self.img.0 as f32) as u32);
        let glass_size = (size.0 / 2, size.1 / 2);
        let sky = [self.target(sky_size, HDR), self.target(sky_size, HDR)]; let shaft = self.target(sh_size, TextureFormat::R8Unorm);
        let lit = self.target(bake_size, self.lit_format); let low = self.target((320, 180), self.lit_format);
        // small until it first rains
        let mist = self.target((1, 1), TextureFormat::Rgba8Unorm); let glass_v = self.target((1, 1), TextureFormat::Rgba8Unorm);
        let g0 = d.create_bind_group(&BindGroupDescriptor { label: None, layout: &self.lg0, entries: &[BindGroupEntry { binding: 0, resource: g_ub.as_entire_binding() }] });
        let dabs = d.create_buffer(&BufferDescriptor { label: None, size: DABS * 16, usage: BufferUsages::VERTEX | BufferUsages::COPY_DST, mapped_at_creation: false });
        let t = &self.tex;
        let scene_b = self.scene_binds(&sky, &shaft, &lit, &low, &glass_v);
        let shaft_b = [self.binds(&self.l_shaft, &[&t[1], &sky[0]]), self.binds(&self.l_shaft, &[&t[1], &sky[1]])];
        let slots = (0..if self.direct { 3 } else { 0 }).map(|_| { let buf = d.create_buffer(&BufferDescriptor { label: None, size: n, usage: BufferUsages::UNIFORM | BufferUsages::MAP_WRITE, mapped_at_creation: true }); Slot { bind: b0(&buf), buf, free: Arc::new(AtomicBool::new(true)) } }).collect();
        View { slots, size, glass_size, b0: b0(&ub), b_small: b0(&ub_small), b_shaft: b0(&ub_shaft), b_bake: b0(&ub_bake), b_low: b0(&ub_low), bake_tex: self.binds(&self.l_bake, &[&t[0], &t[1], &t[2]]),
            ub, ub_small, ub_shaft, ub_bake, ub_low, g_copy: self.binds(&self.lg1, &[&mist]), sky, shaft, lit, low, bake_size, mist, glass_v, scene_b, shaft_b, g_ub, g0, dabs, glass: Glass::new(), mist_fresh: true,
            cur: 0, sky_age: 9.0, sky_span: 0.5, sky_ready: 0, bake_sig: vec![], bake_age: 9.0, bakes: 0, skies: 0, glass_on: true, drops_only: false }
    }
    fn scene_binds(&self, sky: &[TextureView; 2], shaft: &TextureView, lit: &TextureView, low: &TextureView, glass: &TextureView) -> [BindGroup; 2] {
        let t = &self.tex; let b = |a: usize| self.binds(&self.l_scene, &[&t[1], &t[2], lit, low, &sky[a], &sky[1 - a], shaft, glass, &self.shared[1], &t[0]]);
        [b(0), b(1)]
    }

    fn globals(&self, o: &World, v: &View) -> Globals {
        let n = o.now; let s = &o.sky; let hz = self.facts.horizon; let r = std::f32::consts::PI / 180.0;
        let e = (s.sun.alt as f32 * r).sin(); let day = ss(-0.05, 0.46, e); let dusk = (-((e - 0.05) / 0.17).powi(2)).exp(); let night = 1.0 - ss(-0.26, -0.02, e);
        let cc = n.cloud.powf(1.7); let over = ss(0.6, 1.0, n.cloud); let open = dusk * (1.0 - over); let full = s.illum as f32;
        let mut grey = add(add(mul([0.50, 0.55, 0.60], day), [0.005, 0.0075, 0.013]), mul(lerp(if NEW_LOOK { lerp([0.165, 0.122, 0.110], [0.085, 0.092, 0.125], ss(-0.025, -0.15, e)) } else { [0.20, 0.115, 0.115] }, [0.115, 0.125, 0.160], over), dusk));
        grey = mul(grey, (1.0 - 0.62 * n.storm) * (1.0 - 0.25 * n.rain) * (1.0 - 0.25 * over));
        let mut zen = add(lerp([0.0022, 0.0042, 0.0125], [0.042, 0.145, 0.42], day), mul(if NEW_LOOK { [0.006, 0.046, 0.120] } else { [0.050, 0.042, 0.11] }, dusk));
        let mut hor = add(lerp([0.0085, 0.0145, 0.030], [0.32, 0.53, 0.80], day), mul(if NEW_LOOK { lerp([0.86, 0.205, 0.018], [0.20, 0.125, 0.17], ss(-0.025, -0.15, e)) } else { [1.0, 0.36, 0.12] }, dusk));
        zen = lerp(zen, mul(grey, 0.8), over * 0.9); hor = lerp(hor, mul(grey, 1.15), f32::max(over * 0.97, 0.25 * cc));
        let through = (1.0 - 0.97 * n.cloud.powi(3)) * (1.0 - 0.55 * n.fog) * (1.0 - 0.6 * n.storm);
        let sun = mul(add(mul([2.9, 2.62, 2.2], day), mul(if NEW_LOOK { [3.1, 1.12, 0.32] } else { [3.1, 1.32, 0.50] }, dusk * ss(-0.10, 0.05, e))), through);
        let mup = ss(-1.0, 12.0, s.moon.alt as f32);
        let moon = mul([0.185, 0.250, 0.370], night * full.powf(1.3) * mup * (1.0 - 0.92 * cc));
        let amb = add(add(mul(lerp(zen, hor, 0.42 - 0.34 * open), 0.95), mul(grey, 0.30 * n.cloud)), mul([0.0085, 0.0118, 0.0190], 0.6 + (if NEW_LOOK { 2.3 } else { 1.25 }) * night)); let amb = add(amb, mul(if NEW_LOOK { [0.082, 0.070, 0.078] } else { [0.105, 0.070, 0.085] }, open));
        let fog = add(lerp(lerp(hor, mul(add(zen, mul(hor, 0.45)), 0.8), 0.86 * open), mul(grey, 1.12), 0.25 + 0.45 * f32::max(over, n.fog * 0.8)), mul(sun, 0.03));
        // evening haze is softer than the glowing horizon
        let fog = { let q = fog[0] * 0.30 + fog[1] * 0.55 + fog[2] * 0.15; if NEW_LOOK { lerp(fog, [q * 1.30, q * 1.02, q * 0.92], 0.50 * open) } else { lerp(fog, [q * 1.30, q * 1.06, q * 1.12], 0.55 * open) } };
        // We look toward the equator, so both bodies rise on one side, cross and set on the other.
        // The real sky is far wider than a screen, so directions and heights are squeezed to fit.
        let face = if o.lat >= 0.0 { 180.0 } else { 0.0 };
        let sx = |az: f64| { let mut d = (az - face) as f32; while d > 180.0 { d -= 360.0 } while d < -180.0 { d += 360.0 }
            let d = if d.abs() > 90.0 { d.signum() * (90.0 + (d.abs() - 90.0) * 0.15) } else { d }; { let o = self.facts.open; 0.5 * (o[0] + o[1]) + d / 90.0 * 0.5 * (o[1] - o[0]) * 1.12 } };
        let my = |alt: f64| { let a = alt as f32; let o = self.facts.open; if a < 0.0 { hz + a * 0.012 } else if a < 7.0 { hz + (o[2] - hz) * ss(0.0, 7.0, a) } else { o[2] + ((a - 7.0) / 83.0).powf(0.75) * (o[3] - o[2]) } };
        let map = self.map(v.size); let lod = (self.img.0 as f32 * map[0] / v.size.0 as f32).log2().max(0.0);
        let ml = s.moon_light; let hy = |z: f32| z.max(-0.4);
        let mut g = Globals { res: [v.size.0 as f32, v.size.1 as f32, 1.0 / v.size.1 as f32, lod], map,
            sun: [sx(s.sun.az), hy(hz - 0.02 + e), hz + (if NEW_LOOK { 0.12 } else { 0.22 }) - e * 1.7, hz], moon: [sx(s.moon.az), my(s.moon.alt), 0.030, night],
            moonl: [ml[0] as f32, ml[1] as f32, ml[2] as f32, s.moon_tilt as f32], zen: w(zen, n.cloud), hor: w(hor, n.rain), sunc: w(sun, n.wind), amb: w(amb, n.fog), fogc: w(fog, o.snow), grey: w(grey, n.fall), moonc: w(moon, o.wet),
            misc: [n.storm, o.flash, o.bolt, day], time: [o.t % 3600.0, o.sway % 6283.185, o.wind_path, o.cloud_path], water: [self.facts.waterline, (v.glass_on && v.glass.active()) as u32 as f32, 0.0, self.facts.aspect],
            cur: [o.cursor[0], o.cursor[1], o.vel[0], o.vel[1]], meteor: o.meteor, extra: [0.0, full, o.cloud_path, o.clock], clock: self.facts.clock, wisp: [0.0; 4], wispc: [0.0; 4], rip: o.ripples, fly: Zeroable::zeroed(), leaf: Zeroable::zeroed(), dials: self.facts.dials, skip: [self.skip as f32, 0.0, 0.0, 0.0] };
        let l = |c: C| c[0] * 0.25 + c[1] * 0.6 + c[2] * 0.15; g.extra[0] = l(sun) / (l(sun) + l(amb) + 0.01);
        let (wp, wc) = o.wisps.look(self.facts.aspect * 0.5, if self.facts.waterline > 0.05 { self.facts.waterline } else { 0.34 }); g.wisp = [wp[0], wp[1], wp[2], o.fade]; g.wispc = wc;
        for k in 0..14 { let f = k as f32; let t = o.t;
            let mut p = [(hs(f, 1.0) - 0.5) * self.facts.aspect * 0.95 + 0.05 * (t * 0.23 + f * 2.0).sin(), self.facts.waterline.max(0.22) - 0.10 + 0.26 * hs(f, 2.0) + 0.02 * (t * 0.31 + f * 3.7).sin()];
            let d = [o.cursor[0] - p[0], o.cursor[1] - p[1]]; let q = 0.55 * (-(d[0] * d[0] + d[1] * d[1]) * 9.0).exp(); p[0] += d[0] * q; p[1] += d[1] * q;
            g.fly[k] = [p[0], p[1], (0.5 + 0.5 * (t * (0.7 + 0.5 * hs(f, 4.0)) + f * 5.0).sin()).powi(5), 0.0];
            let z = hs(f, 8.0) + o.wind_path * (0.35 + 0.3 * hs(f, 3.0)) * 0.33; let (i, x) = (z.floor(), z.fract());
            g.leaf[k] = [(x - 0.5) * self.facts.aspect * 1.15, 0.12 + 0.55 * hs(f, i % 97.0 + 20.0) + 0.04 * (t * 1.4 + f).sin() - 0.1 * x, (t * (1.4 + 2.0 * hs(f, 5.0)) + f) % 62.83, hs(f, 6.0)]; }
        g
    }

    /// Advances and draws one frame. `cursor` is the pointer on this screen, 0..1 from the top left.
    pub fn draw(&self, v: &mut View, o: &World, dt: f32, cursor: Option<[f32; 2]>, out: &TextureView) {
        let mut enc = self.device.create_command_encoder(&Default::default());
        let aspect = v.size.0 as f32 / v.size.1 as f32;
        if v.glass_on { v.glass.step(dt, o.now.rain, aspect, if o.interactive { cursor.map(|c| [c[0] * aspect, c[1]]) } else { None }); } else { v.glass.clear(); }
        let mut g = self.globals(o, v);
        let pass = |enc: &mut CommandEncoder, t: &TextureView, p: &RenderPipeline, b: &[&BindGroup]| {
            let mut r = enc.begin_render_pass(&RenderPassDescriptor { color_attachments: &[Some(RenderPassColorAttachment { view: t, depth_slice: None, resolve_target: None, ops: Operations { load: LoadOp::Clear(Color::BLACK), store: StoreOp::Store } })], ..Default::default() });
            r.set_pipeline(p); for (i, x) in b.iter().enumerate() { r.set_bind_group(i as u32, *x, &[]); } r.draw(0..3, 0..1); };
        // relight
        v.bake_age += dt;
        let sig: Vec<f32> = [g.sun[0], g.sun[1], g.sun[2], o.snow * 2.0, o.wet, g.moon[0] * 0.2, (o.clock * 60.0).floor(), g.moon[3] * 0.5, o.now.storm * 0.2].into_iter().chain([g.sunc, g.amb, g.moonc].iter().flat_map(|c| c[..3].iter().map(|x| (x + 0.004).ln() * 0.35))).collect();
        let moved = v.bake_sig.is_empty() || sig.iter().zip(&v.bake_sig).any(|(a, b)| (a - b).abs() > 0.004);
        if !v.drops_only && moved && (v.bake_sig.is_empty() || v.bake_age > if o.live { 0.4 } else { 0.06 }) {
            let mut b = g; b.res = [v.bake_size.0 as f32, v.bake_size.1 as f32, 1.0 / v.bake_size.1 as f32, (self.img.0 as f32 / v.bake_size.0 as f32).log2().max(0.0)];
            self.queue.write_buffer(&v.ub_bake, 0, bytemuck::bytes_of(&b)); pass(&mut enc, &v.lit, &self.p_bake, &[&v.b_bake, &v.bake_tex]);
            b.res = [320.0, 180.0, 1.0 / 180.0, (self.img.0 as f32 / 320.0).log2()];
            self.queue.write_buffer(&v.ub_low, 0, bytemuck::bytes_of(&b)); pass(&mut enc, &v.low, &self.p_bake, &[&v.b_low, &v.bake_tex]);
            v.bake_sig = sig; v.bake_age = 0.0; v.bakes += 1;
        }
        // clouds: always hold the picture before and the picture after this moment
        v.sky_age += dt;
        while !v.drops_only && (v.sky_ready < 2 || v.sky_age >= v.sky_span) {
            let (tgt, ahead) = if v.sky_ready == 0 { (v.cur, 0.0) } else if v.sky_ready == 1 { v.sky_age = 0.0; (1 - v.cur, 1.0) }
                else { v.sky_age = (v.sky_age - v.sky_span).min(v.sky_span * 0.5); v.cur = 1 - v.cur; (1 - v.cur, 1.0) };
            v.sky_span = if o.live { 1.0 } else { 0.2 };
            let mut k = g; let sz = (1344.0, (1344.0 * v.size.1 as f32 / v.size.0 as f32).floor()); k.res = [sz.0, sz.1, 1.0 / sz.1, 0.0];
            k.extra[2] = o.cloud_path + ahead * v.sky_span * (0.0016 + o.now.wind * 0.012);
            // each cloud picture needs its own numbers, so it goes in its own submission
            let mut e2 = self.device.create_command_encoder(&Default::default());
            self.queue.write_buffer(&v.ub_small, 0, bytemuck::bytes_of(&k)); pass(&mut e2, &v.sky[tgt], &self.p_sky, &[&v.b_small]);
            if g.sunc[0] > 0.03 { k.res = [256.0, (256.0 * v.size.1 as f32 / v.size.0 as f32).floor(), 0.0, 0.0]; self.queue.write_buffer(&v.ub_shaft, 0, bytemuck::bytes_of(&k)); pass(&mut e2, &v.shaft, &self.p_shaft, &[&v.b_shaft, &v.shaft_b[tgt]]); }
            self.queue.submit([e2.finish()]); v.sky_ready = (v.sky_ready + 1).min(2); v.skies += 1;
        }
        g.water[2] = (v.sky_age / v.sky_span).clamp(0.0, 1.0);
        // drops
        if v.glass_on && v.glass.active() {
            if v.mist.texture().width() == 1 {
                v.mist = self.target(v.glass_size, TextureFormat::Rgba8Unorm); v.glass_v = self.target(v.glass_size, TextureFormat::Rgba8Unorm); v.mist_fresh = true;
                v.scene_b = self.scene_binds(&v.sky, &v.shaft, &v.lit, &v.low, &v.glass_v); v.g_copy = self.binds(&self.lg1, &[&v.mist]);
            }
            let cap = DABS as usize; let gs = &v.glass; let ne = gs.erase.len().min(cap / 2); let nt = gs.tiny.len().min(cap / 4); let nb = gs.big.len().min(cap / 4);
            let all: Vec<Dab> = gs.erase[..ne].iter().chain(&gs.tiny[..nt]).chain(&gs.big[..nb]).copied().collect();
            if !all.is_empty() { self.queue.write_buffer(&v.dabs, 0, bytemuck::cast_slice(&all)); }
            self.queue.write_buffer(&v.g_ub, 0, bytemuck::cast_slice(&[aspect, gs.fade, 0.0f32, 0.0]));
            let (ne, nt, nb) = (ne as u32, nt as u32, nb as u32);
            { let load = if v.mist_fresh { LoadOp::Clear(Color::TRANSPARENT) } else { LoadOp::Load }; v.mist_fresh = false;
              let mut r = enc.begin_render_pass(&RenderPassDescriptor { color_attachments: &[Some(RenderPassColorAttachment { view: &v.mist, depth_slice: None, resolve_target: None, ops: Operations { load, store: StoreOp::Store } })], ..Default::default() });
              r.set_bind_group(0, &v.g0, &[]); r.set_vertex_buffer(0, v.dabs.slice(..));
              if gs.fade > 0.0 && (o.t * 4.0).fract() < dt * 4.0 { r.set_pipeline(&self.p_dry); r.draw(0..3, 0..1); }
              r.set_pipeline(&self.p_wipe); r.draw(0..4, 0..ne); r.set_pipeline(&self.p_drop); r.draw(0..4, ne..ne + nt); }
            { let mut r = enc.begin_render_pass(&RenderPassDescriptor { color_attachments: &[Some(RenderPassColorAttachment { view: &v.glass_v, depth_slice: None, resolve_target: None, ops: Operations { load: LoadOp::Clear(Color::TRANSPARENT), store: StoreOp::Store } })], ..Default::default() });
              r.set_bind_group(0, &v.g0, &[]); r.set_pipeline(&self.p_copy); r.set_bind_group(1, &v.g_copy, &[]); r.draw(0..3, 0..1);
              r.set_pipeline(&self.p_drop); r.set_vertex_buffer(0, v.dabs.slice(..)); r.draw(0..4, ne + nt..ne + nt + nb); }
        } else if v.mist.texture().width() > 1 { // dry again: give the memory back
            v.mist = self.target((1, 1), TextureFormat::Rgba8Unorm); v.glass_v = self.target((1, 1), TextureFormat::Rgba8Unorm);
            v.scene_b = self.scene_binds(&v.sky, &v.shaft, &v.lit, &v.low, &v.glass_v); v.g_copy = self.binds(&self.lg1, &[&v.mist]);
        }
        if v.drops_only { self.queue.submit([enc.finish()]); return; }
        let slot = v.slots.iter().find(|s| s.free.swap(false, Ordering::AcqRel));
        match slot { Some(s) => { s.buf.slice(..).get_mapped_range_mut().copy_from_slice(bytemuck::bytes_of(&g)); s.buf.unmap(); } None => self.queue.write_buffer(&v.ub, 0, bytemuck::bytes_of(&g)) }
        pass(&mut enc, out, &self.p_scene, &[slot.map_or(&v.b0, |s| &s.bind), &v.scene_b[v.cur]]); self.queue.submit([enc.finish()]);
        // ready to write again once the chip has read it
        if let Some(s) = slot { let f = s.free.clone(); s.buf.slice(..).map_async(MapMode::Write, move |r| if r.is_ok() { f.store(true, Ordering::Release); }); }
    }
}
