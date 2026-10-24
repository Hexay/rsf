// RRP's indirect lighting (our own code, read from the disassembly of
// `Hidden/RustRenderPipeline/DeferredIndirectLighting` pass 0 + CombineLighting): indirect diffuse
// (ambient SH + reflection probe) and specular (probe, preintegrated FGD) per G-buffer texel.
// N, V: Bevy world axes; n_unity: the same normal in Unity axes (for the SH).

import rsf_game::rrp_gbuffer::{GBuffer, material_code};
import rsf_game::rrp_bindings::{env_brdf_lut, lut_sampler, sky, sh_eval, pfgd};

// Material code 0 (and every code our G-buffer does not produce).
fn standard_indirect(g: GBuffer, N: vec3<f32>, n_unity: vec3<f32>, V: vec3<f32>) -> vec3<f32> {
    let p = 1.0 - min(g.smoothness, 0.925976);
    let f0 = g.f0;
    let nv = max(dot(N, V), 1e-4);
    let fgd = pfgd(sqrt(nv), p);
    let spec_fgd = f0 * (fgd.y - fgd.x) + fgd.x;
    let R = reflect(-V, N);
    // HDRP's GetSpecularDominantDir, then towards R as roughness^4 grows.
    let a = 1.0 - p * p;
    let lf = (sqrt(a) + p * p) * saturate(a * a + a * nv * nv);
    let t = min(p * p * p * p, 1.0);
    let dir = mix(mix(N, R, lf), R, min(t * t * (3.0 - 2.0 * t), 1.0));
    let env = sky(dir, p * (1.7 - 0.7 * p) * 6.0) * g.occlusion;
    let spec_occ = saturate(dot(f0, vec3(0.33)) * 50.0);
    let spec = env * spec_fgd * spec_occ * (1.0 + f0 * (1.0 / fgd.y - 1.0));
    let ambient = max(sh_eval(n_unity), vec3(0.0)) + sky(R, 6.0);
    return g.diffuse * ambient * g.occlusion * (fgd.z + 0.5) + spec;
}

// Core/Foliage (code 9): its G-buffer pass sets RT3.a bit 8, which takes the EnvBRDF branch.
fn foliage_indirect(g: GBuffer, N: vec3<f32>, n_unity: vec3<f32>, V: vec3<f32>) -> vec3<f32> {
    let p = 1.0 - min(g.smoothness, 0.925976);
    let occ = g.occlusion;
    let nv = dot(N, V);
    let R = 2.0 * nv * N - V;
    let pp = p * p;
    let dir = N + (1.0 - pp) * (sqrt(1.0 - pp) + pp) * (R - N);
    let diffuse = g.diffuse * (max(sky(dir, 5.0), vec3(0.0)) + max(sh_eval(n_unity), vec3(0.0))) * occ;
    let f0 = 0.08 * f32(g.rt2.z & 255u) / 255.0;
    let lut = textureSampleLevel(env_brdf_lut, lut_sampler, vec2(saturate(nv), p), 0.0).xy;
    let col = f0 * lut.x + saturate(f0 * 50.0) * lut.y;
    let spec_occ = saturate(pow(abs(nv + occ), exp2(-16.0 * p - 1.0)) - 1.0 + occ);
    return diffuse + col * sky(dir, 5.0 + 1.2 * log2(p)) * spec_occ * occ;
}

fn indirect(g: GBuffer, N: vec3<f32>, n_unity: vec3<f32>, V: vec3<f32>) -> vec3<f32> {
    if material_code(g) == 9u {
        return foliage_indirect(g, N, n_unity, V);
    }
    return standard_indirect(g, N, n_unity, V);
}
