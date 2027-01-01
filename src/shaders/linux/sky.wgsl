// Volumetric clouds and air, drawn small and only twice a second.
fn den(x: vec3f, h: f32, fine: bool) -> f32 {
  let cp = g.extra.z; let c0 = g.zen.a;
  let w = vec3f(cp * 1.6, cp * 0.12, cp * 0.5);
  let n = textureSampleLevel(vol, rep, x * vec3f(0.105, 0.13, 0.105) + w, 0.0).r;
  let prof = smoothstep(0.0, 0.18, h) * (1.0 - smoothstep(0.45, 1.0, h) * (1.0 - 0.55 * c0));
  let c = mix(0.82, 0.10, pow(c0, 0.75));
  var d = clamp((n * (0.35 + 0.65 * prof) - c) / (1.0 - c), 0.0, 1.0) * prof;
  if (fine && d > 0.0) {
    let e1 = 1.0 - textureSampleLevel(vol, rep, x * 0.47 + w * 2.6, 0.0).g;
    let e2 = 1.0 - textureSampleLevel(vol, rep, x * 0.80 + w * 3.2, 0.0).g;
    d = clamp(d - e1 * 0.34 * (1.0 - d) * (1.0 - 0.5 * c0) - e2 * 0.13 * (1.0 - d) * (1.0 - 0.6 * c0), 0.0, 1.0);
    // the finest wisps, only where a cloud is thin enough to show them
    if (d > 0.0 && d < 0.7) { let e3 = 1.0 - textureSampleLevel(vol, rep, x * 1.93 + w * 4.1, 0.0).g; d = clamp(d - e3 * 0.13 * (1.0 - d) * (1.0 - 0.6 * c0), 0.0, 1.0); }
  }
  return d;
}
@fragment fn fs(@builtin(position) f: vec4f) -> @location(0) vec4f {
  let p = pic(toq(uvof(f))); let hz = g.sun.w;
  let y = clamp((p.y - hz) / (1.05 - hz), 0.0, 1.0);
  let dusk = clamp((g.hor.r - g.hor.b) * 1.3, 0.0, 1.0); var sky = mix(g.hor.rgb, g.zen.rgb, pow(y, 0.55));
  // a sunset goes from orange through pale gold to blue; mixing orange straight into blue would give pink
  if (dusk > 0.0) { let gold = vec3f(g.hor.r * 0.62, g.hor.r * 0.365, g.hor.r * 0.15); sky = mix(sky, mix(mix(g.hor.rgb, gold, smoothstep(0.02, 0.32, y)), g.zen.rgb * vec3f(0.9, 1.25, 1.15), smoothstep(0.16, 0.85, y)), dusk); }
  let sd2 = dot(p - g.sun.xy, p - g.sun.xy);
  sky += g.sunc.rgb * (0.0085 / (sd2 * 5.0 + 0.020) + 0.022 / (sd2 * 5.0 + 0.30)) * (0.7 + 0.5 * g.amb.a);
  // high thin cloud, so a clear sky is never flat
  let ci = textureSampleLevel(vol, rep, vec3f(p.x * 0.42 + p.y * 0.30 + g.extra.z * 1.2, p.y * 1.5 - p.x * 0.20, 0.37), 0.0).r; let cj = textureSampleLevel(vol, rep, vec3f(p.x * 1.1 + p.y * 0.5 + g.extra.z * 1.8, p.y * 4.6 - p.x * 0.5, 0.71), 0.0).r;
  let cirrus = smoothstep(0.42, 0.86, ci * 0.65 + cj * 0.45) * smoothstep(0.02, 0.35, y) * (1.0 - g.zen.a * 0.8);
  sky = mix(sky, g.grey.rgb * 0.75 + g.sunc.rgb * 0.17 + g.moonc.rgb * 0.10, cirrus * 0.30);
  let dir = normalize(vec3f(p.x, p.y - hz + 0.05, 0.95));
  var T = 1.0; var c = vec3f(0.0);
  if (dir.y > 0.012) {
    let night = g.sunc.r < 0.03;
    let aim = select(g.sun.xy, g.moon.xy, night);
    var ld = normalize(vec3f(aim.x, aim.y - hz, 0.95)); let mu = dot(dir, ld);
    ld.y = max(ld.y, 0.10); ld = normalize(ld);
    let lc = select(g.sunc.rgb, g.moonc.rgb, night);
    let t0 = 1.25 / dir.y; let st = min(1.3 / dir.y, 5.5) / 30.0;
    var t = t0 + st * (0.25 + 0.4 * fract(52.9829189 * fract(dot(f.xy, vec2f(0.06711056, 0.00583715)))));
    let gg = 0.62; let hg = (1.0 - gg * gg) / pow(1.0 + gg * gg - 2.0 * gg * mu, 1.5) * 0.30 + 0.42;
    for (var i = 0; i < 30; i++) {
      let x = dir * t; let h = (x.y - 1.25) / 1.3; let d = den(x, h, true);
      if (d > 0.004) {
        var od = 0.0;
        for (var k = 1; k <= 3; k++) { let fk = f32(k); let v = x + ld * 0.0715 * fk * fk; od += den(v, (v.y - 1.25) / 1.3, false) * 0.13 * fk; }
        let E = exp(-od * 8.5) * 0.60 + exp(-od * 1.6) * 0.17;
        var S = lc * E * hg * 1.15 + g.grey.rgb * (0.20 + 0.54 * clamp(h, 0.0, 1.0)) * (1.0 - 0.45 * g.misc.x * smoothstep(0.2, 0.8, d)) + g.zen.rgb * 0.18 * (1.0 - g.zen.a);
        S /= 1.0 + 0.50 * max(S.r, max(S.g, S.b)); // keeps shape and colour in the brightest parts
        let a = 1.0 - exp(-d * st * 8.5 * smoothstep(0.0, 0.30, d)); c += T * a * S; T *= 1.0 - a;
        if (T < 0.02) { break; }
      }
      t += st;
    }
    c = mix(c, g.hor.rgb * (1.0 - T), 1.0 - exp(-max(t0 - 3.0, 0.0) * 0.055));
    // clouds melt into the haze before the horizon; no hard line behind the skyline
    let melt = smoothstep(0.03, 0.17, dir.y); c *= melt; T = mix(1.0, T, melt);
  }
  sky = sky * T + c;
  let fog = g.amb.a;
  let veil = clamp(exp(-max(p.y - hz, 0.0) * (11.0 - 8.5 * fog)) * (0.10 + 0.9 * fog) + smoothstep(0.15, 0.6, fog) * 0.97 + g.grey.a * 0.35 + g.hor.a * g.zen.a * 0.18, 0.0, 0.985);
  return vec4f(mix(sky, g.fogc.rgb, veil), T * (1.0 - veil));
}
