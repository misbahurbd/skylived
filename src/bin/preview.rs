//! Draws stills without a window, for checking looks and speed.
//! preview pack.sky out.png W H lat lon unix time-of-day weather [seconds] [wipe]
#[cfg(target_os = "linux")]
fn main() {
    use engine::{astro, render::*, scene::Pack, weather::*};
    use wgpu::*;
    let a: Vec<String> = std::env::args().collect();
    let bytes = std::fs::read(&a[1]).unwrap(); let pack = Pack::read(&bytes).expect("pack"); let sb = std::fs::read("assets/shared.sky").unwrap(); let shared = Pack::read(&sb).unwrap();
    let (w, h): (u32, u32) = (a[3].parse().unwrap(), a[4].parse().unwrap());
    let (lat, lon, unix): (f64, f64, f64) = (a[5].parse().unwrap(), a[6].parse().unwrap(), a[7].parse().unwrap());
    let inst = Instance::new(&InstanceDescriptor { backends: Backends::VULKAN, flags: InstanceFlags::ALLOW_UNDERLYING_NONCOMPLIANT_ADAPTER, ..Default::default() });
    let ad = pollster::block_on(inst.request_adapter(&Default::default())).unwrap(); println!("drawing on {}", ad.get_info().name);
    let gpu = Gpu::sized(&ad, &shared, &pack, TextureFormat::Rgba8Unorm, &[(w, h)]).unwrap(); let mut v;
    let tex = gpu.device.create_texture(&TextureDescriptor { label: None, size: Extent3d { width: w, height: h, depth_or_array_layers: 1 }, mip_level_count: 1, sample_count: 1, dimension: TextureDimension::D2, format: TextureFormat::Rgba8Unorm, usage: TextureUsages::RENDER_ATTACHMENT | TextureUsages::COPY_SRC, view_formats: &[] });
    let tv = tex.create_view(&Default::default());
    let buf = gpu.device.create_buffer(&BufferDescriptor { label: None, size: (w as u64 * 4).div_ceil(256) * 256 * h as u64, usage: BufferUsages::COPY_DST | BufferUsages::MAP_READ, mapped_at_creation: false });
    for job in a[8].split(',') {
        let p: Vec<&str> = job.split(':').collect(); // time:weather:seconds:mode
        let t = astro::moment(p[0], unix, lat, lon); let mut o = World::new(lat, lon, t); o.live = false; o.open = gpu.facts.open;
        o.goal = Weather::preset(p[1]).expect("weather"); o.settle(); let secs: f32 = p.get(2).map_or(1.0, |x| x.parse().unwrap()); let mode = p.get(3).copied().unwrap_or("");
        v = gpu.view((w, h)); let n = (secs * 30.0) as usize;
        for i in 0..n { let f = i as f32 / n as f32; o.step(1.0 / 30.0, t);
            let cur = if mode == "wipe" { let k = (f * 6.0 - 4.2).clamp(0.0, 1.6); Some([0.2 + k * 0.36, 0.42 + 0.16 * (k * 7.0).sin()]) } else { None };
            if let Some(c) = cur { o.point(gpu.to_scene((w, h), c), 1.0 / 30.0); }
            if i == 0 && mode == "ping" { o.wisps.send([1.0, 0.5, 0.14], 1.0); }
            if i + 1 == n { if mode == "flash" { o.click([0.12, 0.8], gpu.facts.horizon); o.flash = 1.0; o.bolt = 0.25; } if mode == "ripple" { for k in 0..5 { o.ripples[k] = [-0.12 + k as f32 * 0.07, 0.10 + 0.02 * k as f32, 0.9 - k as f32 * 0.17, 0.9]; } } if mode == "meteor" { o.meteor = [-0.2, 0.93, 1.0, 0.35]; } }
            let seq = std::env::var("SEQ").ok(); let from = std::env::var("FROM").ok().and_then(|x| x.parse::<usize>().ok()).unwrap_or(0);
            v.drops_only = i + 1 < n && !(seq.is_some() && i >= from);
            gpu.draw(&mut v, &o, 1.0 / 30.0, cur, &tv);
            if let (Some(d), true) = (&seq, i >= from) { save(&gpu, &tex, &buf, w, h, &format!("{d}/{:05}.png", i - from)); }
            if i % 8 == 0 { gpu.device.poll(PollType::Wait).unwrap(); } }
        let name = format!("{}-{}{}{}.png", p[0], p[1].replace(' ', ""), if mode.is_empty() { "" } else { "-" }, mode);
        save(&gpu, &tex, &buf, w, h, &format!("{}/{name}", a[2]));
        println!("{name}  sun {:.1} alt {:.1} az  moon {:.1} alt {:.1} az {:.0}% lit  relights {} skies {} in {n} frames", o.sky.sun.alt, o.sky.sun.az, o.sky.moon.alt, o.sky.moon.az, o.sky.illum * 100.0, v.bakes, v.skies);
    }
}
#[cfg(target_os = "linux")]
fn save(gpu: &engine::render::Gpu, tex: &wgpu::Texture, buf: &wgpu::Buffer, w: u32, h: u32, path: &str) {
    use wgpu::*;
        let mut e = gpu.device.create_command_encoder(&Default::default());
        let bpr = (w * 4).div_ceil(256) * 256;
        e.copy_texture_to_buffer(tex.as_image_copy(), TexelCopyBufferInfo { buffer: buf, layout: TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(bpr), rows_per_image: Some(h) } }, Extent3d { width: w, height: h, depth_or_array_layers: 1 });
        gpu.queue.submit([e.finish()]); buf.slice(..).map_async(MapMode::Read, |r| r.unwrap()); gpu.device.poll(PollType::Wait).unwrap();
        let d = buf.slice(..).get_mapped_range(); let mut px = Vec::with_capacity((w * h * 4) as usize);
        for y in 0..h as usize { px.extend_from_slice(&d[y * bpr as usize..][..w as usize * 4]); } drop(d); buf.unmap();
        let mut enc = png::Encoder::new(std::fs::File::create(path).unwrap(), w, h); enc.set_color(png::ColorType::Rgba); enc.set_depth(png::BitDepth::Eight); enc.write_header().unwrap().write_image_data(&px).unwrap();
}
#[cfg(not(target_os = "linux"))]
fn main() { println!("The still renderer runs on Linux; on a Mac, run the app."); }
