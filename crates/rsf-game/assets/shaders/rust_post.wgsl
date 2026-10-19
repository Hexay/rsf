// rsf-game post (our own code): Rust Render Pipeline's colour chain on the HDR target before
// Bevy's tonemapping (set to None): auto-exposure multiplier, post exposure, white balance (LMS),
// contrast in LogC, lift/gamma/gain, saturation, Hable piecewise curve. Same maths as
// src/lighting/grade.rs; Rust side: src/lighting/post.rs.

// Bevy's fullscreen vertex stage output, declared here so this module stays self-contained.
struct FullscreenVertexOutput {
    @builtin(position) position: vec4<f32>,
    @location(0) uv: vec2<f32>,
}

struct RustPost {
    exposure: vec4<f32>,
    wb_lms: vec4<f32>,
    lift: vec4<f32>,
    inv_gamma: vec4<f32>,
    gain: vec4<f32>,
    curve: vec4<f32>,
    toe_a: vec4<f32>,
    toe_b: vec4<f32>,
    mid_a: vec4<f32>,
    mid_b: vec4<f32>,
    shoulder_a: vec4<f32>,
    shoulder_b: vec4<f32>,
}

@group(0) @binding(0) var screen: texture_2d<f32>;
@group(0) @binding(1) var screen_sampler: sampler;
@group(0) @binding(2) var<uniform> post: RustPost;

const LUMA: vec3<f32> = vec3(0.2126, 0.7152, 0.0722);
const LOGC_CUT: f32 = 0.011361;
const LOGC_A: f32 = 5.555556;
const LOGC_B: f32 = 0.047996;
const LOGC_C: f32 = 0.244161;
const LOGC_D: f32 = 0.386036;
const LOGC_E: f32 = 5.301883;
const LOGC_F: f32 = 0.092819;
const MID_GREY: f32 = 0.4135884;

fn to_logc(x: vec3<f32>) -> vec3<f32> {
    let hi = LOGC_C * log2(LOGC_A * x + LOGC_B) * 0.30103 + LOGC_D;
    return select(LOGC_E * x + LOGC_F, hi, x > vec3(LOGC_CUT));
}

fn from_logc(x: vec3<f32>) -> vec3<f32> {
    let hi = (exp2((x - LOGC_D) / LOGC_C * 3.3219281) - LOGC_B) / LOGC_A;
    return select((x - LOGC_F) / LOGC_E, hi, x > vec3(LOGC_E * LOGC_CUT + LOGC_F));
}

fn segment(x: f32, a: vec4<f32>, b: vec4<f32>) -> f32 {
    let x0 = (x - a.x) * a.z;
    var y0 = 0.0;
    if x0 > 0.0 {
        y0 = exp(b.x + b.y * log(x0));
    }
    return y0 * a.w + a.y;
}

fn hable(x: f32) -> f32 {
    let n = x * post.curve.x;
    if n < post.curve.y {
        return segment(n, post.toe_a, post.toe_b);
    }
    if n < post.curve.z {
        return segment(n, post.mid_a, post.mid_b);
    }
    return segment(n, post.shoulder_a, post.shoulder_b);
}

@fragment
fn fragment(in: FullscreenVertexOutput) -> @location(0) vec4<f32> {
    let src = textureSample(screen, screen_sampler, in.uv);
    var c = min(src.rgb * post.exposure.x, vec3(60.0)) * post.exposure.y;
    let lin_to_lms = mat3x3<f32>(
        vec3(3.90405e-1, 7.08416e-2, 2.31082e-2),
        vec3(5.49941e-1, 9.63172e-1, 1.28021e-1),
        vec3(8.92632e-3, 1.35775e-3, 9.36245e-1),
    );
    let lms_to_lin = mat3x3<f32>(
        vec3(2.85847, -2.10182e-1, -4.18120e-2),
        vec3(-1.62879, 1.15820, -1.18169e-1),
        vec3(-2.48910e-2, 3.24281e-4, 1.06867),
    );
    c = lms_to_lin * ((lin_to_lms * c) * post.wb_lms.xyz);
    c = max(from_logc((to_logc(c) - MID_GREY) * post.exposure.z + MID_GREY), vec3(0.0));
    c = c * post.gain.xyz + post.lift.xyz;
    c = sign(c) * pow(abs(c), post.inv_gamma.xyz);
    let l = dot(c, LUMA);
    c = max(vec3(l) + (c - vec3(l)) * post.exposure.w, vec3(0.0));
    let out = vec3(hable(c.r), hable(c.g), hable(c.b));
    return vec4(saturate(out), src.a);
}
