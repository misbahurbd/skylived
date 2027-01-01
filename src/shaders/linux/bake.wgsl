// Lights the forest. Runs only when the light, the wet or the snow has changed enough to see.
@group(1) @binding(0) var t_alb: texture_2d<f32>;
@group(1) @binding(1) var t_map: texture_2d<f32>; // depth, sky, water, falling water
@group(1) @binding(2) var t_rel: texture_2d<f32>; // facing, snow catch, leaves
@fragment fn fs(@builtin(position) f: vec4f) -> @location(0) vec4f {
  let q = vec2f(f.x / g.res.x, 1.0 - f.y / g.res.y); let u = vec2f(q.x, 1.0 - q.y); let p = pic(q); let lod = g.res.w;
  let L3 = vec3f(0.25, 0.6, 0.15);
  let m = textureSampleLevel(t_map, smp, u, lod); let n = textureSampleLevel(t_rel, smp, u, max(lod + g.skip.x - 1.0, 0.0));
  var alb = textureSampleLevel(t_alb, smp, u, lod).rgb;
  let nx = n.r * 2.0 - 1.0; let sn = n.g; let fol = n.b;
  let det = clamp(dot(alb, L3) / (dot(textureSampleLevel(t_alb, smp, u, 5.0 - g.skip.x).rgb, L3) + 0.004), 0.2, 2.4);
  let wet = g.moonc.a; let snow = g.fogc.a;
  alb = mix(alb, pow(alb, vec3f(1.20)) * 0.88, wet);
  var L = g.sun.xy - p; let ld = length(L); L /= ld + 0.2;
  let ndl = clamp(0.62 + 0.85 * nx * L.x + 0.9 * (sn - 0.42) * max(L.y, 0.0), 0.04, 1.8);
  let hit = mix(0.16, 1.0, smoothstep(-0.10, 0.12, p.y - g.sun.z));
  let sun = g.sunc.rgb * ndl * hit;
  let amb = g.amb.rgb * (0.50 + 0.50 * clamp(det, 0.0, 1.4)) + g.moonc.rgb * 1.7 * (0.55 + 0.5 * nx * sign(g.moon.x - p.x)) * (0.6 + 0.4 * det);
  var col = alb * (amb + sun);
  col += alb * g.sunc.rgb * fol * exp(-ld * 2.4) * hit * vec3f(0.80, 0.82, 0.20) * min(det, 1.5); // light through leaves
  col += wet * (g.amb.rgb * 0.9 + g.sunc.rgb * 0.15) * pow(clamp(det * 0.55, 0.0, 1.0), 3.0) * 0.055 * (0.35 + 0.65 * fol);
  // eyes see little colour by moonlight
  col = mix(col, dot(col, L3) * vec3f(0.78, 0.96, 1.30), 0.42 * g.moon.w);
  // the clock grown into the trunk: carved marks, real hands, a warm lamp behind the wood after dark
  var lamp = vec3f(0.0);
  let e = (p - g.clock.xy) / max(g.clock.zw, vec2f(0.0001)); let cr = length(e);
  if (cr < 4.5 && g.clock.z > 0.0) {
    let aa = 1.3 * g.res.z / g.clock.z; let glow = 0.95 * g.moon.w + 0.25 * g.misc.x * (1.0 - g.moon.w); let warm = vec3f(1.0, 0.52, 0.17);
    var ink = 0.0; var shadow = 0.0; var hub = 0.0;
    if (cr < 1.0) {
      let a12 = atan2(e.x, e.y) / 6.2831853 * 12.0; let near12 = round(a12); let q3 = abs(fract(near12 / 3.0 + 0.5) - 0.5) < 0.01; let ta = near12 / 12.0 * 6.2831853;
      let d12 = vec2f(sin(ta), cos(ta)); let al = dot(e, d12); let ac = abs(e.x * d12.y - e.y * d12.x);
      let hw = select(0.020, 0.036, q3); ink = (1.0 - smoothstep(hw - aa, hw + aa, ac)) * smoothstep(select(0.76, 0.66, q3) - aa, select(0.76, 0.66, q3) + aa, al) * (1.0 - smoothstep(0.86 - aa, 0.86 + aa, al)) * 0.85;
      let hh = g.extra.w; for (var i = 0; i < 2; i++) {
        let ang = select(hh / 12.0, fract(hh), i == 1) * 6.2831853; let hd = vec2f(sin(ang), cos(ang)); let len = select(0.50, 0.76, i == 1); let w0 = select(0.062, 0.042, i == 1);
        for (var j = 0; j < 2; j++) { let o = select(vec2f(0.0), vec2f(clamp(-L.x, -1.0, 1.0) * 0.035, -0.045), j == 1); let v = e - o; let x = dot(v, hd); let y = abs(v.x * hd.y - v.y * hd.x);
          let w1 = w0 * (1.0 - 0.72 * clamp(x / len, 0.0, 1.0)); let sf = select(aa, 0.035, j == 1); let c = (1.0 - smoothstep(w1 - sf, w1 + sf, y)) * smoothstep(-0.13 - sf, -0.13 + sf, x) * (1.0 - smoothstep(len - sf, len + sf, x));
          if (j == 1) { shadow = max(shadow, c); } else { ink = max(ink, c); } } }
      hub = 1.0 - smoothstep(0.075 - aa, 0.075 + aa, cr);
      col *= 1.0 - 0.42 * shadow; col = mix(col, vec3f(0.020, 0.015, 0.012) * (amb + sun), ink); col = mix(col, vec3f(0.34, 0.20, 0.07) * (amb + sun * (0.7 + 0.5 * e.y)), hub);
      lamp = warm * glow * (0.150 - 0.075 * cr * cr) * (1.0 - 0.94 * max(ink, hub)) * (0.75 + 0.5 * det) * (1.0 - smoothstep(0.92, 1.0, cr));
    } else { lamp = alb * warm * glow * 0.55 * exp(-(cr - 1.0) * 1.5); }
  }
  // lamps the picture brings itself: windows, street lights, lit clock faces
  var glowmap = 1.0 - n.a; var inked = 0.0; var on_dial = false;
  for (var k = 0; k < 3; k++) { let d = g.dials[k * 2]; if (d.z <= 0.0) { continue; }
    let v0 = p - d.xy; if (abs(v0.x) > d.z * 1.7 || abs(v0.y) > d.w * 1.9) { continue; }
    let tone = g.dials[k * 2 + 1]; let e2 = vec2f(v0.x / d.z, (v0.y - v0.x * tone.x) / d.w); if (length(e2) < 1.7) { on_dial = true; } if (length(e2) > 1.0) { continue; }
    let soft2 = 1.2 * g.res.z / d.z; var hand = 0.0; var shade = 0.0; let hh2 = g.extra.w;
    for (var i = 0; i < 2; i++) { let a2 = select(hh2 / 12.0, fract(hh2), i == 1) * 6.2831853; let hd2 = vec2f(sin(a2), cos(a2)); let len2 = select(0.58, 0.92, i == 1); let w2 = select(0.058, 0.040, i == 1);
      for (var j = 0; j < 2; j++) { let o2 = select(vec2f(0.0), vec2f(clamp(-L.x, -1.0, 1.0) * 0.04, -0.045), j == 1); let vv2 = e2 - o2; let x2 = dot(vv2, hd2); let y2 = abs(vv2.x * hd2.y - vv2.y * hd2.x);
        let t2 = clamp(x2 / len2, -0.4, 1.0); let half = w2 * mix(select(1.0, 1.7, x2 < 0.0 && tone.y < 0.5), 0.34, max(t2, 0.0)); let sf2 = select(soft2, 0.05, j == 1); let back = select(-0.26, -0.10, tone.y > 0.5);
        let c2 = (1.0 - smoothstep(half - sf2, half + sf2, y2)) * smoothstep(back - sf2, back + sf2, x2) * (1.0 - smoothstep(len2 - sf2, len2 + sf2, x2));
        if (j == 1) { shade = max(shade, c2); } else { hand = max(hand, c2); } } }
    hand = max(hand, 1.0 - smoothstep(0.075 - soft2, 0.075 + soft2, length(e2)));
    col *= 1.0 - 0.30 * shade * step(tone.y, 0.5); col = mix(col, mix(vec3f(0.013, 0.012, 0.012), vec3f(0.55, 0.52, 0.44), tone.y) * (amb + sun), hand); inked = max(inked, hand); }
  if (glowmap > 0.01) { let on = clamp(g.moon.w * 1.25 + 0.55 * g.misc.x * (1.0 - g.moon.w) + 0.35 * smoothstep(0.6, 1.0, g.amb.a * 1.6), 0.0, 1.0);
    let hue = select(h1(floor(q * vec2f(150.0, 96.0))), 0.9, on_dial); let tint = mix(vec3f(1.0, 0.50, 0.16), vec3f(1.0, 0.76, 0.46), hue); lamp += tint * glowmap * on * mix(alb * 4.5, vec3f(0.62), smoothstep(0.13, 0.45, max(glowmap, m.b * 0.45))) * (1.0 - 0.97 * inked); }
  let grain = h1(floor(q * vec2f(1900.0, 1100.0)));
  let s = smoothstep(1.10 - snow, 1.55 - snow, (sn + 0.05 * grain) * smoothstep(0.98, 1.10, length((p - g.clock.xy) / max(g.clock.zw, vec2f(0.0001))))) * step(0.01, snow);
  let white = vec3f(0.83, 0.87, 0.93) * (g.amb.rgb * 0.92 + g.moonc.rgb * 0.9 + sun * 0.34) * (0.52 + 0.44 * clamp(det, 0.0, 1.4));
  col = mix(col, white, s * 0.95 * (1.0 - m.b));
  return vec4f(col + lamp, 1.0);
}
