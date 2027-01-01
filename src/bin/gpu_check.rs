//! Lists the graphics drivers the engine can use and times real frames on each.
//! gpu_check [pack.sky] [width] [height]      run from the repository root
#[cfg(target_os = "linux")]
fn main() {
    use engine::{render::Gpu, scene::Pack, weather::{Weather, World}};
    use std::time::Instant;
    use wgpu::*;
    let a: Vec<String> = std::env::args().collect(); let get = |i: usize, d: &str| a.get(i).cloned().unwrap_or(d.into());
    let bytes = std::fs::read(get(1, "assets/Wallpapers/ali-amjad-clock.sky")).expect("wallpaper file"); let pack = Pack::read(&bytes).expect("wallpaper");
    let sb = std::fs::read("assets/shared.sky").expect("assets/shared.sky"); let shared = Pack::read(&sb).expect("shared");
    let (w, h): (u32, u32) = (get(2, "1600").parse().unwrap(), get(3, "900").parse().unwrap());
    // older chips such as Intel Haswell have a Vulkan driver that is marked incomplete; ask to see those too
    let inst = Instance::new(&InstanceDescriptor { backends: Backends::VULKAN | Backends::GL, flags: InstanceFlags::ALLOW_UNDERLYING_NONCOMPLIANT_ADAPTER, ..Default::default() });
    for ad in inst.enumerate_adapters(Backends::all()) {
        let i = ad.get_info(); println!("\n{} | {:?} | {:?} | {} {}", i.name, i.backend, i.device_type, i.driver, i.driver_info);
        println!("  compressed textures: {}   compliant: {}", ad.features().contains(Features::TEXTURE_COMPRESSION_BC), ad.get_downlevel_capabilities().is_webgpu_compliant());
        if i.device_type == DeviceType::Cpu { println!("  software drawing, not timed"); continue; }
        let t = Instant::now(); let gpu = match Gpu::sized(&ad, &shared, &pack, TextureFormat::Rgba8Unorm, &[(w, h)]) { Ok(g) => g, Err(e) => { println!("  cannot be used: {e}"); continue; } };
        println!("  loaded in {:.2} s", t.elapsed().as_secs_f32());
        let out = gpu.device.create_texture(&TextureDescriptor { label: None, size: Extent3d { width: w, height: h, depth_or_array_layers: 1 }, mip_level_count: 1, sample_count: 1, dimension: TextureDimension::D2, format: TextureFormat::Rgba8Unorm, usage: TextureUsages::RENDER_ATTACHMENT, view_formats: &[] }).create_view(&Default::default());
        for (name, scale) in [("Clear", 1.0f32), ("Rain", 1.0), ("Rain", 0.6)] {
            let (w, h) = ((w as f32 * scale) as u32, (h as f32 * scale) as u32); let small; let out = if scale == 1.0 { &out } else { small = gpu.device.create_texture(&TextureDescriptor { label: None, size: Extent3d { width: w, height: h, depth_or_array_layers: 1 }, mip_level_count: 1, sample_count: 1, dimension: TextureDimension::D2, format: TextureFormat::Rgba8Unorm, usage: TextureUsages::RENDER_ATTACHMENT, view_formats: &[] }).create_view(&Default::default()); &small };
            let now = 1798500000.0; let t = engine::astro::moment("noon", now, 24.9, 91.87); let mut o = World::new(24.9, 91.87, t); o.open = gpu.facts.open; o.goal = Weather::preset(name).unwrap(); o.settle();
            let mut v = gpu.view((w, h)); let mut frame = |o: &mut World| { o.step(1.0 / 30.0, t); gpu.draw(&mut v, o, 1.0 / 30.0, None, out); gpu.device.poll(PollType::Wait).unwrap(); };
            for _ in 0..5 { frame(&mut o); }
            let (s, c) = (Instant::now(), cpu()); let mut worst = 0f32; let mut n = 0;
            while n < 150 && s.elapsed().as_secs() < 8 { let f = Instant::now(); frame(&mut o); worst = worst.max(f.elapsed().as_secs_f32() * 1000.0); n += 1; }
            let e = s.elapsed().as_secs_f64(); println!("  {name:<6} {w}x{h}: {:.1} ms a frame, worst {worst:.0} ms, {:.1} ms of processor time a frame ({n} frames)", e * 1000.0 / n as f64, (cpu() - c) * 1000.0 / n as f64);
        }
    }
}
/// processor seconds this program has used
#[cfg(target_os = "linux")]
fn cpu() -> f64 { let s = std::fs::read_to_string("/proc/self/stat").unwrap_or_default(); let v: Vec<f64> = s.rsplit(')').next().unwrap_or("").split_whitespace().skip(11).take(2).filter_map(|x| x.parse().ok()).collect(); v.iter().sum::<f64>() / 100.0 }
#[cfg(not(target_os = "linux"))]
fn main() { println!("This check runs on Linux."); }
