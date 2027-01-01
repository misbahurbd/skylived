// The one pass that runs every frame.
@group(1) @binding(0) var t_map: texture_2d<f32>;
@group(1) @binding(1) var t_rel: texture_2d<f32>;
@group(1) @binding(2) var t_lit: texture_2d<f32>;
@group(1) @binding(3) var t_low: texture_2d<f32>;
@group(1) @binding(4) var t_sky0: texture_2d<f32>;
@group(1) @binding(5) var t_sky1: texture_2d<f32>;
@group(1) @binding(6) var t_shaft: texture_2d<f32>;
@group(1) @binding(7) var t_glass: texture_2d<f32>;
@group(1) @binding(8) var t_moon: texture_2d<f32>;
@group(1) @binding(9) var t_alb: texture_2d<f32>;

var<private> drop: f32 = 0.0; // how much of this pixel is seen through a raindrop, which shrinks the scene and so needs a softer picture
fn at(q: vec2f) -> vec2f { return vec2f(q.x, 1.0 - q.y); }
fn sky_at(q: vec2f) -> vec4f { // blends two cloud pictures so they drift smoothly; four soft taps hide their size
  let u = clamp(at(touv(q)), vec2f(0.002), vec2f(0.998)); let e = 1.0 / vec2f(textureDimensions(t_sky0)); let f = vec2f(e.x, -e.y);
  let a = textureSampleLevel(t_sky0, smp, u + e, 0.0) + textureSampleLevel(t_sky0, smp, u - e, 0.0) + textureSampleLevel(t_sky0, smp, u + f, 0.0) + textureSampleLevel(t_sky0, smp, u - f, 0.0);
  let b = textureSampleLevel(t_sky1, smp, u + e, 0.0) + textureSampleLevel(t_sky1, smp, u - e, 0.0) + textureSampleLevel(t_sky1, smp, u + f, 0.0) + textureSampleLevel(t_sky1, smp, u - f, 0.0);
  return mix(a, b, g.water.z) * 0.25;
}
// wind and the cursor's own breeze: near leaves move most
fn warp(q: vec2f) -> vec2f {
  let r = textureSampleLevel(t_map, smp, at(q), 1.0 - g.skip.x).r; let f = textureSampleLevel(t_rel, smp, at(q), 1.0).b;
  if (f < 0.01) { return q; }
  let wind = g.sunc.a; let n = soft(vec2f(q.x * 3.0 - g.time.z * 0.16, q.y * 2.0), g.time.x * 0.006);
  let near = smoothstep(0.60, 0.92, r);
  var a = near * (wind * wind * 0.017 * (n - 0.25) + (0.0007 + 0.0045 * wind) * (n + 0.3) * sin(g.time.y * 0.8 + q.x * 16.0 + q.y * 8.0));
  a += (1.0 - near) * r * (0.0004 + wind * 0.0050) * (n * 1.6 - 0.5 + 0.4 * sin(g.time.y * 0.6 + q.x * 24.0 + n * 3.0));
  let d = pic(q) - g.cur.xy; a += g.cur.z * 0.0060 * exp(-dot(d, d) * 70.0) * (0.35 + near);
  return q - vec2f(a * f, -abs(a) * f * 0.25);
}
fn moon_disc(p: vec2f) -> vec4f { // rgb, coverage
  let m = (p - g.moon.xy) / g.moon.z; let r2 = dot(m, m); if (r2 > 1.0) { return vec4f(0.0); }
  let n = vec3f(m, sqrt(1.0 - r2));
  let ct = cos(g.moonl.w); let st = sin(g.moonl.w); let k = vec2f(ct * m.x + st * m.y, -st * m.x + ct * m.y);
  let uv = vec2f(0.5 + atan2(k.x, n.z) / 6.28318, 0.5 - asin(clamp(k.y, -1.0, 1.0)) / 3.14159);
  let alb = textureSampleLevel(t_moon, smp, uv, 0.0).rgb;
  let lit = smoothstep(-0.02, 0.22, dot(n, g.moonl.xyz));
  let earth = 0.010 * (1.0 - g.extra.y);
  return vec4f(pow(alb, vec3f(1.25)) * vec3f(1.0, 0.97, 0.90) * (lit * 1.25 + earth), 1.0 - smoothstep(0.90, 1.0, r2));
}
fn heavens(p: vec2f, vis: f32) -> vec3f {
  var s = vec3f(0.0); let night = g.moon.w;
  if (night > 0.01 && vis > 0.02) {
    let sp = p * 170.0; let ci = floor(sp); let r = h1(ci);
    if (r > 0.90) {
      let st = smoothstep(0.20, 0.0, length(fract(sp) - 0.5 - 0.4 * (vec2f(h1(ci + 3.0), h1(ci + 7.0)) - 0.5)));
      s += mix(vec3f(1.0, 0.82, 0.62), vec3f(0.68, 0.82, 1.2), h1(ci + 11.0)) * st * (0.10 + 1.9 * pow(h1(ci + 5.0), 9.0)) * (0.8 + 0.2 * sin(g.time.x * 2.3 + r * 400.0));
    }
    let ax = p.x * 0.80 - p.y + 0.78; let band = exp(-ax * ax * 20.0);
    if (band > 0.02) { let mw = soft(p * 4.2, 0.31) * 0.75 + soft(p * 11.0, 0.67) * 0.4; let dust = smoothstep(0.42, 0.72, soft(p * 6.5 + ax * 3.0, 0.12)) * exp(-ax * ax * 80.0);
      s += vec3f(0.095, 0.105, 0.155) * band * mw * mw * 1.5 * (1.0 - 0.8 * dust); s += band * step(0.80, h1(floor(p * 430.0))) * 0.045 * mw; }
    s *= night * (1.0 - 0.45 * g.extra.y * smoothstep(-0.05, 0.1, g.moon.y - g.sun.w));
    let me = g.meteor; if (me.w < 1.2) { // shooting star
      let dv = normalize(vec2f(me.z, -0.42)); let head = me.xy + dv * me.w * 0.62; let e = p - head; let al = -dot(e, dv); let ac = abs(e.x * dv.y - e.y * dv.x);
      s += vec3f(0.85, 0.93, 1.1) * step(0.0, al) * exp(-al * 17.0) * smoothstep(0.0022, 0.0, ac) * 2.6 * (1.0 - smoothstep(0.6, 1.2, me.w)); }
  }
  let m = moon_disc(p); // also there, pale, in a daytime sky, as in life
  let show = mix(0.10, 1.0, night);
  s = mix(s, m.rgb * show, m.a * select(0.0, 1.0, night > 0.5)) + m.rgb * show * m.a * select(1.0, 0.0, night > 0.5);
  let md = p - g.moon.xy; s += g.moonc.rgb * (0.010 / (dot(md, md) + 0.012));
  let sd = length(p - g.sun.xy); s += g.sunc.rgb * smoothstep(0.0215, 0.0185, sd) * mix(1.2, 14.0, g.misc.w * g.misc.w);
  return s * vis;
}
fn bolt(p: vec2f) -> vec3f {
  let fl = g.misc.y; if (fl < 0.02) { return vec3f(0.0); }
  let bx = g.misc.z; let z = fract(bx * 7.3);
  let x0 = bx + (soft(vec2f(p.y * 5.0, 1.0), z) - 0.5) * 0.24 + (soft(vec2f(p.y * 26.0, 5.0), z) - 0.5) * 0.045 + (soft(vec2f(p.y * 90.0, 9.0), z) - 0.5) * 0.012;
  let x1 = x0 + (0.80 - p.y) * (0.45 * (z - 0.5)) + (soft(vec2f(p.y * 22.0, 2.0), z + 0.4) - 0.5) * 0.09;
  let on = smoothstep(g.sun.w - 0.02, g.sun.w + 0.08, p.y);
  let core = 0.00080 / (abs(p.x - x0) + 0.00035) + 0.00026 / (abs(p.x - x1) + 0.0004) * step(p.y, 0.80);
  return vec3f(0.80, 0.88, 1.30) * fl * on * (core + 0.10 * exp(-abs(p.x - x0) * 4.5)) * (1.0 - g.amb.a * 0.8);
}
fn outside(q0: vec2f) -> vec3f { // sky, or land with air in front of it
  let q = warp(q0); let p = pic(q0); let m = textureSampleLevel(t_map, smp, at(q), g.res.w + 3.0 * drop);
  var sky = vec3f(0.0);
  if (m.g > 0.004) {
    let s = sky_at(q0); sky = s.rgb + heavens(p, s.a) + bolt(p);
    sky += g.misc.y * vec3f(0.55, 0.66, 1.0) * (1.0 - s.a) * (0.10 + 0.5 * exp(-abs(p.x - g.misc.z) * 3.5));
    let rs = smoothstep(0.05, 0.4, g.hor.a) * smoothstep(0.25, 1.2, g.sunc.r) * g.misc.w; // rainbow: sun and rain together
    if (rs > 0.01) { let rb = length((p - vec2f(-g.sun.x * 0.8 - 0.05, g.sun.w - 0.28)) * vec2f(1.0, 1.04)) - 0.66; sky += clamp(1.0 - abs(vec3f(rb) - vec3f(0.017, 0.003, -0.012)) * 62.0, vec3f(0.0), vec3f(1.0)) * rs * 0.15; }
  }
  if (m.g > 0.996) { return sky; }
  var col = textureSampleLevel(t_lit, smp, at(q), 0.0).rgb; if (drop > 0.0) { col = mix(col, textureSampleLevel(t_low, smp, at(q), 0.0).rgb, drop * 0.9); }
  let dist = 1.0 / (m.r * m.r + 0.045);
  if (m.a > 0.02 && m.b < 0.02) { // falling water, carried down in two crossfaded phases
    let a = fract(g.time.x * 0.55); let b = fract(g.time.x * 0.55 + 0.5); let k = 0.030 / (1.0 + dist * 0.08);
    let fa = textureSampleLevel(t_lit, smp, at(q + vec2f(0.0, k * (a - 0.5))), 0.0).rgb; let fb = textureSampleLevel(t_lit, smp, at(q + vec2f(0.0, k * (b - 0.5))), 0.0).rgb;
    col = mix(col, mix(fa, fb, abs(a * 2.0 - 1.0)) * (0.92 + 0.35 * soft(vec2f(q.x * 60.0, q.y * 14.0 + g.time.x * 1.6), 0.4)), m.a);
  }
  let cs = smoothstep(0.10, 0.45, g.zen.a) * (1.0 - smoothstep(0.75, 1.0, g.zen.a)); // cloud shadows cross the land
  if (cs > 0.01) { let sh = smoothstep(0.42, 0.62, soft(vec2f(p.x * 1.3 - g.time.w * 9.0, p.y * 1.9 + 3.0), 0.5)); col *= 1.0 - cs * sh * 0.72 * g.extra.x; }
  let alb = textureSampleLevel(t_alb, smp, at(q), g.res.w + 0.5).rgb;
  col += g.misc.y * vec3f(0.60, 0.72, 1.0) * (alb * 2.4 + g.fogc.a * 0.10) * (0.55 + 0.9 * exp(-abs(p.x - g.misc.z) * 2.0)) * mix(0.12, 1.0, smoothstep(0.97, 1.05, length((pic(q) - g.clock.xy) / max(g.clock.zw, vec2f(0.0001)))));
  if (g.wisp.z > 0.0) { let e = p - g.wisp.xy; col += alb * g.wispc.rgb * g.wisp.z * 0.022 / (dot(e, e) + 0.012); } // a passing light touches the land
  if (g.wispc.a > 0.0 && g.clock.z > 0.0) { let c = length((p - g.clock.xy) / g.clock.zw); col += g.wispc.rgb * g.wispc.a * (0.55 * (1.0 - smoothstep(0.86, 1.0, c)) * (0.25 + alb) + alb * 0.9 * exp(-max(c - 1.0, 0.0) * 1.3) * step(1.0, c)); }
  // air, by measured distance; the cursor parts the mist
  let w1 = soft(vec2f(p.x * 1.6 - g.time.w * 4.0, p.y * 4.2), g.time.x * 0.0030); let w2 = soft(vec2f(p.x * 4.0 - g.time.w * 7.0, p.y * 11.0), 0.5 + g.time.x * 0.0042);
  let low = smoothstep(g.sun.w + 0.14, g.water.x + 0.02, p.y) * smoothstep(g.water.x - 0.12, g.water.x + 0.01, p.y); let fog = g.amb.a;
  var k = 0.0085 + 0.0045 * g.zen.a + pow(fog, 1.6) * 0.42 * (0.45 + 1.1 * w1) + g.hor.a * 0.013 + g.grey.a * 0.024;
  k += low * smoothstep(0.40, 0.72, w1 * 0.6 + w2 * 0.45) * (fog * 0.24 + g.moonc.a * 0.012 + 0.0035);
  let cd = p - g.cur.xy; k *= 1.0 - 0.45 * exp(-dot(cd, cd) * 60.0) * clamp(length(g.cur.zw) * 2.0, 0.0, 1.0);
  let sl = length(g.sun.xy - p);
  let air = g.fogc.rgb * (1.0 + g.misc.y * 0.6) + g.sunc.rgb * 0.055 * exp(-sl * 2.3) * (0.35 + fog);
  col = mix(air, col, exp(-dist * k));
  return mix(col, sky, m.g);
}
fn n2(p: vec2f, z: f32) -> f32 { return textureSampleLevel(vol, rep, vec3f(p * 0.21, z), 0.0).r - 0.5; }
fn rings(q: vec2f, amt: f32) -> f32 {
  var s = 0.0; for (var k = 0; k < 2; k++) { let v = q + f32(k) * vec2f(3.7, 1.9); let i = floor(v); let r = h1(i + f32(k) * 17.0);
    let tt = g.time.x * (1.1 + 0.6 * r) + r * 9.0; let ph = fract(tt); let c = 0.5 + 0.3 * (vec2f(h1(i + floor(tt)), h1(i + floor(tt) + 9.0)) - 0.5);
    s += smoothstep(0.045, 0.0, abs(length(fract(v) - c) - ph * 0.30)) * (1.0 - ph) * (1.0 - ph) * step(h1(i + floor(tt) * 3.0), amt); } return s; }

@fragment fn fs(@builtin(position) f: vec4f) -> @location(0) vec4f {
  let uv0 = uvof(f); var uv = uv0; var gl = vec4f(0.0); var ga = 0.0;
  if (g.water.y > 0.5) { // drops bend everything behind them, upside down like real water
    gl = textureSampleLevel(t_glass, smp, vec2f(uv0.x, 1.0 - uv0.y), 0.0); ga = smoothstep(0.30, 0.75, gl.a); drop = ga;
    if (ga > 0.0) { let n = (gl.xy / max(gl.a, 0.01) - 0.5) * 2.0; uv = clamp(uv0 + vec2f(-n.x * g.res.y / g.res.x, n.y) * 0.17 * ga, vec2f(0.0), vec2f(1.0)); }
  }
  let q = toq(uv); let p = pic(q); let m0 = textureSampleLevel(t_map, smp, at(q), g.res.w + 3.0 * drop);
  var col = vec3f(0.0); let wm = m0.b;
  if (wm < 0.996) { col = outside(q); }
  if (wm > 0.004) {
    let wl = g.water.x; let dy = max(wl - q.y, 0.0); let z = 1.0 / (dy + 0.05); let w = vec2f(p.x * z, z * 3.0); let wind = g.sunc.a; let snow = g.fogc.a;
    let ice = smoothstep(0.55, 0.9, snow) * 0.6; let px = z * z * 3.0 * g.res.z; let T = g.time.x;
    let a = n2(vec2f(w.x * 2.4 + T * 0.15, w.y * 3.1), T * 0.045) * (1.0 - smoothstep(0.10, 0.28, px));
    let b = n2(vec2f(w.x * 7.0 - T * 0.2, w.y * 8.0), 0.3 + T * 0.07) * (1.0 - smoothstep(0.05, 0.13, px));
    var rg = 0.0; if (g.hor.a > 0.01) { let rk = 1.0 - smoothstep(0.08, 0.30, px); if (rk > 0.0) { rg = rings(w * vec2f(1.9, 1.0), g.hor.a * 1.1) * rk; } }
    var tw = vec2f(0.0); // ripples from the cursor
    for (var i = 0; i < 8; i++) { let r = g.rip[i]; if (r.z < 2.6 && r.y < wl + 0.02) { let e = (p - r.xy) * vec2f(1.0, 2.6); let l = length(e); let front = r.z * 0.20; let x = l - front;
      let h = sin(x * 170.0) * exp(-x * x * 2600.0) * exp(-r.z * 1.7) * r.w; tw += e / (l + 0.002) * h; } }
    let amp = (0.0085 + 0.020 * wind + 0.006 * g.hor.a) * (1.0 - ice * 0.9);
    let off = vec2f((a + b * 0.6) * 0.8, (a + b) * 2.2) * amp * (0.35 + dy * 3.2) + rg * 0.006 + tw * vec2f(0.030, 0.055);
    let rough = clamp(0.28 + wind * 0.5 + g.hor.a * 0.35 + ice, 0.0, 1.0);
    let lit = g.amb.rgb + g.sunc.rgb * 0.45 + g.moonc.rgb * 0.6;
    // ripples must not pull colour from the shore: step back if the sample leaves the water
    var o1 = off; if (textureSampleLevel(t_map, smp, at(q + o1), g.res.w).b < 0.6) { o1 = off * 0.25; }
    let mr = textureSampleLevel(t_map, smp, at(q + o1), g.res.w).a;
    var c = mix(textureSampleLevel(t_lit, smp, at(q + o1), 0.0).rgb, textureSampleLevel(t_low, smp, at(q + o1), 0.0).rgb, clamp(rough * 0.9 - 0.25, 0.0, 0.8));
    let sq = vec2f(q.x + off.x * 1.6, g.sun.w + 0.10 + dy * 0.62 + off.y * 1.4); let sk = sky_at(sq); let sp = pic(sq);
    let md = (sp - g.moon.xy) * vec2f(1.0, 0.45); let sd = (sp - g.sun.xy) * vec2f(1.0, 0.45);
    let mirrored = sk.rgb + sk.a * (g.moonc.rgb * g.extra.y * (0.030 / (dot(md, md) + 0.0035)) + g.sunc.rgb * (0.006 / (dot(sd, sd) + 0.004))) + g.misc.y * vec3f(0.55, 0.66, 1.0) * (0.12 + 0.6 * exp(-abs(sp.x - g.misc.z) * 6.0));
    c += mirrored * (0.80 * mr + 0.035 + 0.06 * exp(-dy * 9.0)) + g.misc.y * c * 1.5;
    c += rg * (g.amb.rgb * 0.16 + g.fogc.rgb * 0.05) + max(tw.y, 0.0) * lit * 0.55;
    c += g.sunc.rgb * pow(clamp(0.5 + a * 0.9 + b * 1.1 , 0.0, 1.0), 7.0) * exp(-abs(p.x - g.sun.x) * 3.2) * (0.6 + wind) * smoothstep(1.5, 0.2, g.sun.y) * 0.9;
    c += g.moonc.rgb * pow(clamp(0.5 + a * 0.9 + b * 1.3, 0.0, 1.0), 6.0) * exp(-abs(p.x - g.moon.x) * 5.0) * 5.0 * g.extra.y;
    let fz = smoothstep(0.32, 0.62, soft(w * 0.8, 0.2) + ice * 0.5 - 0.25) * ice;
    c = mix(c, vec3f(0.80, 0.85, 0.92) * (g.amb.rgb * 0.86 + g.moonc.rgb * 0.8 + g.sunc.rgb * 0.30) * (0.85 + 0.25 * soft(w * 3.0, 0.6)), fz * 0.9);
    let mi = soft(vec2f(p.x * 1.9 - g.time.w * 5.0, q.y * 11.0), T * 0.004); let fog = g.amb.a;
    c = mix(c, g.fogc.rgb, clamp(exp(-dy * 22.0) * smoothstep(0.35, 0.7, mi) * (0.08 + fog * 1.1) + pow(fog, 1.5) * (0.25 + 0.5 * mi) * exp(-dy * 3.0), 0.0, 0.92));
    // far water fades into the weather like the land beside it, or the far shore would end in a hard dark line
    let thick = pow(fog, 1.6) * 0.42 * (0.45 + 1.1 * mi) + g.hor.a * 0.013 + g.grey.a * 0.024;
    c = mix(c, g.fogc.rgb, 1.0 - exp(-thick / (m0.r * m0.r + 0.045)));
    col = mix(col, c, wm);
  }
  if (g.sunc.r > 0.03) { let sh = textureSampleLevel(t_shaft, smp, at(uv), 0.0).r; col += g.sunc.rgb * sh * (0.016 + 0.36 * smoothstep(0.0, 0.4, g.amb.a) * (1.0 - g.amb.a * 0.55) + 0.05 * g.moonc.a) * (1.0 - 0.6 * m0.g); }
  // fireflies: warm calm nights; they drift toward the cursor
  let ff = g.moon.w * (1.0 - smoothstep(0.05, 0.3, g.hor.a)) * (1.0 - smoothstep(0.02, 0.2, g.fogc.a + g.grey.a)) * (1.0 - smoothstep(0.3, 0.7, g.sunc.a));
  if (ff > 0.01) { for (var i = 0; i < 14; i++) { let d = length(p - g.fly[i].xy); if (d < 0.12) { col += vec3f(0.85, 0.95, 0.30) * ff * g.fly[i].z * (0.0000020 / (d * d + 0.0000022) + 0.000045 * (1.0 / (d + 0.006) - 7.9)); } } }
  let lv = smoothstep(0.5, 0.85, g.sunc.a) * (1.0 - smoothstep(0.1, 0.4, g.fogc.a));
  if (lv > 0.01) { for (var i = 0; i < 14; i++) { let lf = g.leaf[i]; var v = p - lf.xy; if (dot(v, v) < 0.0002) { let c = cos(lf.z); let s = sin(lf.z); v.x *= 0.72; v = vec2f(c * v.x + s * v.y, -s * v.x + c * v.y); v.y /= 0.2 + 0.5 * abs(sin(lf.z * 1.3));
    col = mix(col, mix(vec3f(0.07, 0.11, 0.02), vec3f(0.22, 0.13, 0.03), lf.w) * (g.amb.rgb + g.sunc.rgb * 0.6), smoothstep(0.0055, 0.0022, length(v * vec2f(0.7, 1.5))) * lv * 0.9); } } }
  if (g.hor.a > 0.01) { let sl = 0.03 + g.sunc.a * 0.34; var acc = 0.0; // falling rain, four depths
    for (var i = 0; i < 4; i++) { let k = f32(i); let sc = 3.2 - k * 0.62; let x = (p.x - (1.0 - p.y) * sl * (1.0 + 0.05 * k) + k * 0.37) * 58.0 * sc; let cx = floor(x); let rr = h1(vec2f(cx, k));
      let yy = q.y * 1.15 * sc + g.time.x * (4.2 + rr * 1.6) + rr * 17.0; let cy = floor(yy); let fy = fract(yy); if (h1(vec2f(cx, cy + k * 31.0)) < g.hor.a * 0.55) {
        acc += smoothstep(0.085 + 0.012 * k, 0.0, abs(fract(x) - 0.35 - 0.3 * rr)) * smoothstep(0.0, 0.10, fy) * smoothstep(0.42, 0.12, fy) * (0.12 + 0.085 * k); } }
    let lu = dot(col, vec3f(0.3, 0.6, 0.1)); col += (g.fogc.rgb * 0.55 + g.sunc.rgb * 0.05 + 0.006 + g.misc.y * 0.3) * acc * mix(0.62, 0.26, smoothstep(0.1, 0.7, lu)); }
  if (g.grey.a > 0.01) { for (var i = 0; i < 6; i++) { let k = f32(i); let sc = 48.0 - k * 5.8; // snowfall
      var v = p; v.x -= g.time.z * (0.10 + 0.035 * k) + 0.010 * sin(g.time.x * 0.8 + p.y * 7.0 + k * 2.0); v.y += g.time.x * (0.035 + 0.013 * k);
      v = vec2f(0.96 * v.x - 0.28 * v.y, 0.28 * v.x + 0.96 * v.y) * sc + k * 13.1; let id = floor(v); if (h1(id + 2.0) < g.grey.a * 0.62) { let rr = h1(id); let c = 0.5 + 0.6 * (vec2f(h1(id + 4.0), h1(id + 8.0)) - 0.5); let ra = 0.05 + 0.07 * rr;
        let a = smoothstep(ra + 0.02 + 0.012 * k, ra * 0.25, length(fract(v) - c)); col = mix(col, vec3f(0.93, 0.96, 1.0) * (g.amb.rgb * 1.05 + g.moonc.rgb * 0.9 + g.sunc.rgb * 0.22 + 0.01), a * (0.75 - 0.08 * k)); } } }
  if (ga > 0.0) { // the drop's own shading: dark rim above, bright below, a small glint
    let n = (gl.xy / max(gl.a, 0.01) - 0.5) * 2.0; let r = length(n);
    col *= mix(1.0, 1.06 - 0.36 * smoothstep(0.45, 1.0, r) * (0.65 - 0.45 * n.y), ga);
    let e = n - vec2f(-0.34, -0.42); col += (g.fogc.rgb * 0.5 + g.sunc.rgb * 0.25 + g.misc.y * 0.6) * exp(-dot(e, e) * 42.0) * ga * 0.8; }
  if (g.wisp.z > 0.0) { let e = p - g.wisp.xy; let d2 = dot(e, e); let day = 0.25 + g.amb.g * 1.6; // the light itself, brighter by day so it still shows
    col += g.wispc.rgb * g.wisp.z * day * (0.00010 / (d2 + 0.000045) + 0.0022 / (d2 + 0.006)) + vec3f(1.0) * g.wisp.z * day * 0.00003 / (d2 + 0.00002);
    if (wm > 0.01) { let w = (p - vec2f(g.wisp.x, 2.0 * g.water.x - g.wisp.y)) * vec2f(1.0, 0.35); col += g.wispc.rgb * g.wisp.z * day * wm * 0.0011 / (dot(w, w) + 0.0018); } }
  let vv = uv0 - 0.5; col *= g.wisp.w; col *= 1.0 - 0.42 * dot(vv, vv);
  col = (col * (2.51 * col + 0.03)) / (col * (2.43 * col + 0.59) + 0.14);
  col = pow(clamp(col, vec3f(0.0), vec3f(1.0)), vec3f(1.0 / 2.2));
  return vec4f(col + (h1(f.xy) - 0.5) * 0.006, 1.0);
}
