// Sun shafts through the trees, drawn very small with the sky.
@group(1) @binding(0) var t_map: texture_2d<f32>;
@group(1) @binding(1) var t_sky: texture_2d<f32>;
@fragment fn fs(@builtin(position) f: vec4f) -> @location(0) vec4f {
  let q = toq(uvof(f)); let sq = vec2f(g.sun.x / g.water.w + 0.5, g.sun.y);
  let d = (sq - q) / 28.0; var x = q + d * h1(f.xy); var acc = 0.0; var w = 1.0;
  for (var i = 0; i < 28; i++) {
    let open = select(textureSampleLevel(t_map, smp, vec2f(x.x, 1.0 - x.y), 3.0 - g.skip.x).g, 1.0, x.y > 1.0);
    let clear = textureSampleLevel(t_sky, smp, clamp(vec2f(touv(x).x, 1.0 - touv(x).y), vec2f(0.0), vec2f(1.0)), 0.0).a;
    acc += open * (0.25 + 0.75 * clear) * w; w *= 0.95; x += d;
  }
  let p = pic(q);
  return vec4f(acc / 28.0 * exp(-length(g.sun.xy - p) * 1.6));
}
