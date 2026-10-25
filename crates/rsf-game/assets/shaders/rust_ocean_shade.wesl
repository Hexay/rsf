// rsf-game ocean: surface normal, foam and sky probe lookups (see rust_ocean_bindings.wesl).

import rsf_game::rust_ocean_bindings::{
    ou, slopes, normals1, normals2, detail_sampler, foam_tex, ramp_tex, ramp_sampler, wave_sample,
    sky_cube, sky_sampler,
};

// Wave normal from the octave slopes, detail normal maps added as vanilla does (x/z offsets
// added, y scaled by the detail's z). The details scroll with Unity's _Time.x = t / 20.
fn surface_normal(u: vec2<f32>, w: vec2<f32>) -> vec3<f32> {
    let s = wave_sample(slopes, u, w);
    let nw = normalize(vec3(-s.x / (1.0 + s.z), 1.0, -s.y / (1.0 + s.w)));
    let t = ou.octave.w * 0.05;
    let uv = u * ou.detail.x;
    let a = textureSample(normals1, detail_sampler, uv - t * ou.anim.xy).rg * 2.0 - 1.0;
    let b = textureSample(normals2, detail_sampler, uv - t * ou.anim.zw).rg * 2.0 - 1.0;
    let d = normalize(
        vec3(a * ou.detail.y, sqrt(1.0 - min(dot(a, a), 1.0)))
            + vec3(b * ou.detail.z, sqrt(1.0 - min(dot(b, b), 1.0)))
    );
    return normalize(vec3(nw.x + d.x, nw.y * d.z, nw.z + d.y));
}

fn cell_hash(c: vec2<f32>) -> vec4<f32> {
    let k = vec4(dot(c, vec2(37.0, 17.0)) + 1.0, dot(c, vec2(11.0, 47.0)) + 2.0,
        dot(c, vec2(41.0, 29.0)) + 3.0, dot(c, vec2(23.0, 31.0)) + 4.0);
    return fract(sin(k) * 103.0);
}

fn foam_corner(p: vec2<f32>, c: vec2<f32>, dx: vec2<f32>, dy: vec2<f32>) -> vec3<f32> {
    let h = cell_hash(c);
    let flip = sign(h.zw - 0.5);
    return textureSampleGrad(foam_tex, detail_sampler, p * flip + h.xy, dx * flip, dy * flip).rgb;
}

// The foam texture tiled stochastically: each cell gets a random offset and mirroring, blended
// across cell borders.
fn foam_texture(u: vec2<f32>) -> vec3<f32> {
    let p = (u * 1.25 + 1.0) / ou.atten.w;
    let dx = dpdx(p);
    let dy = dpdy(p);
    let c = floor(p);
    let t = saturate((fract(p) - 0.25) * 2.0);
    let w = t * t * (3.0 - 2.0 * t);
    let lo = mix(foam_corner(p, c, dx, dy), foam_corner(p, c + vec2(1.0, 0.0), dx, dy), w.x);
    let hi = mix(foam_corner(p, c + vec2(0.0, 1.0), dx, dy), foam_corner(p, c + vec2(1.0, 1.0), dx, dy), w.x);
    return mix(lo, hi, w.y);
}

// Foam colour (rgb) and coverage (a): the ramp-graded texture channels laid over the base foam.
fn foam_layers(mask: f32, tex: vec3<f32>) -> vec4<f32> {
    let l = tex * textureSampleLevel(ramp_tex, ramp_sampler, vec2(mask, 0.0), 0.0).rgb;
    var c = mask * ou.base_foam_color.rgb;
    var a = mask * ou.base_foam_color.a;
    for (var i = 0; i < 3; i++) {
        c = mix(c, ou.foam_color.rgb, l[i]);
        a = mix(a, 1.0, l[i]);
    }
    return vec4(c, a) * ou.foam_color.a;
}

// The sky reflection probe (Unity radiance) along a Bevy-space direction at a mip of Unity's
// 128 px probe, as the RRP lighting pass samples it.
fn sky_probe(dir: vec3<f32>, unity_mip: f32) -> vec3<f32> {
    return textureSampleLevel(sky_cube, sky_sampler, dir, max(unity_mip - ou.probe.y, 0.0)).rgb;
}
