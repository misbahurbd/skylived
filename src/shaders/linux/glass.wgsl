// Water drops on the screen. Colour holds the slope of the water surface.
struct V { @builtin(position) pos: vec4f, @location(0) d: vec2f, @location(1) @interpolate(flat) firm: f32 };
struct S { a: vec4f }; // aspect
@group(0) @binding(0) var<uniform> s: S;
@vertex fn vs(@builtin(vertex_index) i: u32, @location(0) dab: vec4f) -> V {
  let c = vec2f(f32(i & 1u), f32(i >> 1u)) * 2.0 - 1.0; var o: V;
  let p = dab.xy + c * dab.zw * 1.12;
  o.pos = vec4f(p.x / s.a.x * 2.0 - 1.0, 1.0 - p.y * 2.0, 0.0, 1.0); o.d = c * 1.12;
  o.firm = mix(0.42, 1.0, smoothstep(0.0022, 0.0065, dab.w)); // the smallest drops are only a hint, or they look like dirt
  return o;
}
@fragment fn drop(v: V) -> @location(0) vec4f {
  // rounder below, narrower above, as gravity pulls it
  let d = vec2f(v.d.x * (1.0 - 0.16 * v.d.y), v.d.y); let r = length(d); if (r > 1.1) { discard; }
  let a = 1.0 - smoothstep(0.84, 1.02, r);
  let n = d * (0.35 + 0.65 * r * r);
  return vec4f(n * 0.5 + 0.5, sqrt(max(1.0 - r * r, 0.0)), 1.0) * a * v.firm;
}
@fragment fn wipe(v: V) -> @location(0) vec4f { return vec4f(1.0 - smoothstep(0.75, 1.0, length(v.d))); }
@group(1) @binding(0) var t: texture_2d<f32>;
@vertex fn full(@builtin(vertex_index) i: u32) -> @builtin(position) vec4f { let p = vec2f(f32((i << 1u) & 2u), f32(i & 2u)); return vec4f(p * 2.0 - 1.0, 0.0, 1.0); }
@fragment fn copy(@builtin(position) f: vec4f) -> @location(0) vec4f { return textureLoad(t, vec2i(f.xy), 0); }
@fragment fn dry(@builtin(position) f: vec4f) -> @location(0) vec4f { return vec4f(s.a.y); }
