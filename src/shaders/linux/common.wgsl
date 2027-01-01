struct G {
  res: vec4f,    // width, height, 1/height, map mip level
  map: vec4f,    // screen to picture: scale xy, offset xy
  sun: vec4f,    // x, y, shade line, horizon
  moon: vec4f,   // x, y, radius, night
  moonl: vec4f,  // light direction, axis tilt
  zen: vec4f,    // a: cloud
  hor: vec4f,    // a: rain
  sunc: vec4f,   // a: wind
  amb: vec4f,    // a: fog
  fogc: vec4f,   // a: snow cover
  grey: vec4f,   // a: snowfall
  moonc: vec4f,  // a: wetness
  misc: vec4f,   // storm, flash, bolt x, day
  time: vec4f,   // seconds, sway, wind path, cloud path
  water: vec4f,  // waterline, 1 when drops are on the glass, sky blend, picture aspect
  cur: vec4f,    // cursor x, y, velocity x, y
  meteor: vec4f, // x, y, direction, age
  extra: vec4f,  // sun share of land light, moon lit fraction, cloud path of the sky being drawn, clock hours
  clock: vec4f,  // clock face x, y, half width, half height (0 when there is none)
  wisp: vec4f,   // a light crossing the scene: x, y, strength, picture brightness for fades
  wispc: vec4f,  // its colour, and how strongly the clock answers
  rip: array<vec4f, 8>,
  fly: array<vec4f, 14>,
  leaf: array<vec4f, 14>,
  dials: array<vec4f, 6>, // printed clock faces: x, y, half width, half height; then lean, hand colour
  skip: vec4f,   // finest levels left out of the colour and map pictures
};
@group(0) @binding(0) var<uniform> g: G;
@group(0) @binding(1) var smp: sampler;     // clamp, linear
@group(0) @binding(2) var rep: sampler;     // repeat, linear
@group(0) @binding(3) var vol: texture_3d<f32>;

@vertex fn vs(@builtin(vertex_index) i: u32) -> @builtin(position) vec4f {
  let p = vec2f(f32((i << 1u) & 2u), f32(i & 2u));
  return vec4f(p * 2.0 - 1.0, 0.0, 1.0);
}
fn h1(p: vec2f) -> f32 { var q = fract(p.xyx * 0.1031); q += dot(q, q.yzx + 33.33); return fract((q.x + q.y) * q.z); }
// cloud-like noise from the small 3D texture: far cheaper than computing it
fn soft(p: vec2f, z: f32) -> f32 { return textureSampleLevel(vol, rep, vec3f(p * 0.23, z), 0.0).r; }
fn pic(q: vec2f) -> vec2f { return vec2f((q.x - 0.5) * g.water.w, q.y); }
fn uvof(frag: vec4f) -> vec2f { return vec2f(frag.x / g.res.x, 1.0 - frag.y / g.res.y); }
fn toq(uv: vec2f) -> vec2f { return uv * g.map.xy + g.map.zw; }
fn touv(q: vec2f) -> vec2f { return (q - g.map.zw) / g.map.xy; }
