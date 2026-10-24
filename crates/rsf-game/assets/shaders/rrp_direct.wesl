// RRP's directional light (our own code, read from the disassembly of
// `Hidden/RustRenderPipeline/DeferredLighting` pass "Directional Lighting"): GGX with correlated
// Smith visibility, Disney diffuse divided by pi and multiple-scattering energy compensation for
// standard surfaces; Core/Foliage's GGX, Lambert/pi and translucency lobe. Bevy world axes;
// `light` = light colour x shadow.

import rsf_game::rrp_gbuffer::{GBuffer, material_code};
import rsf_game::rrp_bindings::{pfgd, pow5, INV_PI};

fn standard_direct(g: GBuffer, N: vec3<f32>, V: vec3<f32>, L: vec3<f32>, light: vec3<f32>) -> vec3<f32> {
    let p = 1.0 - min(g.smoothness, 0.925976);
    let f0 = g.f0;
    let nv_raw = dot(N, V);
    let nv = max(nv_raw, 1e-4);
    let ecomp = 1.0 / pfgd(sqrt(nv), p).y - 1.0;
    let spec_occ = saturate(dot(f0, vec3(0.33)) * 50.0);
    let nl = dot(N, L);
    let NL = saturate(nl);
    let lv = dot(L, V);
    let inv_len = inverseSqrt(max(2.0 * lv + 2.0, 0.0));
    let nh = saturate((nv_raw + nl) * inv_len);
    let lh = saturate(inv_len * lv + inv_len);
    let a2 = p * p * p * p;
    let d = (nh * a2 - nh) * nh + 1.0;
    let anl = abs(nl);
    let gv = sqrt((-nv * a2 + nv) * nv + a2);
    let gl = sqrt((-anl * a2 + anl) * anl + a2) * nv;
    let dv = a2 * (0.5 * INV_PI) / max(d * d * (anl * gv + gl), 1e-30);
    let x5 = pow5(1.0 - lh);
    let F = f0 * (1.0 - x5) + x5 * spec_occ;
    let spec = max(dv * F * NL, vec3(0.0)) * light;
    // Disney diffuse: fd90 - 1 = 2 LdotH^2 p - 0.5, and 2 LdotH^2 = 1 + L.V.
    let fd = p * lv + p - 0.5;
    let scatter = (1.0 + fd * pow5(1.0 - anl)) * (1.0 + fd * pow5(1.0 - nv));
    let diffuse = g.diffuse * (scatter * 0.307335) * NL * light;
    return spec * (1.0 + f0 * ecomp) + diffuse;
}

fn foliage_direct(g: GBuffer, N: vec3<f32>, V: vec3<f32>, L: vec3<f32>, light: vec3<f32>) -> vec3<f32> {
    let p = 1.0 - min(g.smoothness, 0.925976);
    // This pass reads `_Specular` from RT2.z's 6-bit field; the indirect pass reads the byte.
    let f0 = 0.08 * f32((g.rt2.z & 255u) >> 2u) / 63.0;
    let NL = saturate(dot(N, L));
    let H = normalize(V + L);
    let nv = min(abs(dot(N, V)) + 1e-5, 1.0);
    let vh = saturate(dot(V, H));
    let nh = saturate(dot(N, H));
    let a = max(p, 0.08) * max(p, 0.08);
    let a2 = a * a;
    let dd = (nh * a2 - nh) * nh + 1.0;
    let D = select(INV_PI, a2 / (dd * dd) * INV_PI, dd * dd != a2);
    let vis = 0.5 / (NL * (nv * (1.0 - a) + a) + nv * (NL * (1.0 - a) + a));
    let x5 = pow5(1.0 - vh);
    let F = f0 * (1.0 - x5) + saturate(f0 * 50.0) * x5;
    let brdf = g.diffuse * INV_PI + vec3(F * vis * D);
    let wrap = saturate((dot(-N, L) + 0.5) * 0.444444);
    let back = saturate(dot(V, -L));
    let q = 1.0 - 0.64 * back * back;
    let translucency = g.f0 * (wrap * 0.114592 / (q * q));
    return light * (brdf * NL + translucency);
}

fn directional(g: GBuffer, N: vec3<f32>, V: vec3<f32>, L: vec3<f32>, light: vec3<f32>) -> vec3<f32> {
    if max(light.r, max(light.g, light.b)) <= 0.0 {
        return vec3(0.0);
    }
    if material_code(g) == 9u {
        return foliage_direct(g, N, V, L, light);
    }
    return standard_direct(g, N, V, L, light);
}
