fn main() { for l in std::io::stdin().lines() { let v: Vec<f64> = l.unwrap().split(' ').map(|x| x.parse().unwrap()).collect(); let s = engine::astro::sky(v[0], v[1], v[2]);
    println!("{} {} {} {} {} {} {} {}", s.sun.alt, s.sun.az, s.moon.alt, s.moon.az, s.illum, s.waxing, s.moon_light[0], s.moon_light[1]); } }
