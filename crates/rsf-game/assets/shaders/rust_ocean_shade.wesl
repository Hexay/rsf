// rsf-game ocean: surface normal, foam and environment lookups (see rust_ocean_bindings.wesl).
// The sky comes from whatever environment map light the camera carries (Bevy's view bindings),
// so the water reflects the same sky the rest of the scene is lit by.

import bevy_pbr::render::mesh_view_bindings as vb;
import rsf_game::rust_ocean_bindings::{
    ou, slopes, normals1, normals2, detail_sampler, foam_tex, ramp_tex, ramp_sampler, wave_sample,
};

// Wave normal from the octave slopes, detail normal maps added as vanilla does (x/z offsets
// added, y scaled by the detail's z).
fn surface_normal(u: vec2<f32>, w: vec2<f32>) -> vec3<f32> {
    let s = wave_sample(slopes, u, w);
    let nw = normalize(vec3(-s.x / (1.0 + s.z), 1.0, -s.y / (1.0 + s.w)));
    let t = ou.octave.w;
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

struct Env {
    radiance: vec3<f32>,
    irradiance: vec3<f32>,
}

fn cube_dir(d: vec3<f32>) -> vec3<f32> {
    var r = bevy_render::maths::quat_rotate(vb::light_probes.view_rotation, d);
    // Cube maps are left-handed.
    r.z = -r.z;
    return r;
}

// Specular radiance along `r` (mip by roughness) and irradiance from above; without an
// environment map, a flat grey-blue sky in cd/m² (the scale of the camera's 1500 environment).
fn environment(r: vec3<f32>, mip_frac: f32) -> Env {
    var e = Env(vec3(750.0, 900.0, 1125.0), vec3(600.0, 675.0, 750.0));
    @if(ENVIRONMENT_MAP) {
    let idx = vb::light_probes.view_cubemap_index;
    if idx >= 0 {
        let level = mip_frac * f32(vb::light_probes.smallest_specular_mip_level_for_view);
        let k = vb::light_probes.intensity_for_view;
        @if(MULTIPLE_LIGHT_PROBES_IN_ARRAY) {
        e.radiance = textureSampleLevel(vb::specular_environment_maps[idx], vb::environment_map_sampler, cube_dir(r), level).rgb * k;
        e.irradiance = textureSampleLevel(vb::diffuse_environment_maps[idx], vb::environment_map_sampler, cube_dir(vec3(0.0, 1.0, 0.0)), 0.0).rgb * k;
        }
        @if(!MULTIPLE_LIGHT_PROBES_IN_ARRAY) {
        e.radiance = textureSampleLevel(vb::specular_environment_map, vb::environment_map_sampler, cube_dir(r), level).rgb * k;
        e.irradiance = textureSampleLevel(vb::diffuse_environment_map, vb::environment_map_sampler, cube_dir(vec3(0.0, 1.0, 0.0)), 0.0).rgb * k;
        }
    }
    }
    return e;
}
