//! A forward pass's serialized render state as wgpu state, for one material (state values a
//! material float drives are resolved here). Numbers are Unity's public `BlendMode`, `BlendOp`,
//! `CompareFunction` and `ColorWriteMask` enums. Bevy-free: shader-oracle uses it too.
//! docs/client/MATERIALS-XLATE.md § Forward.

use rsf_assets::shader::RenderState;
use rsf_shader_xlate::gpu::wgpu::{BlendComponent, BlendFactor, BlendOperation, BlendState, ColorWrites, CompareFunction};

/// Queues after this draw back to front (Unity's `RenderQueue.GeometryLast`).
pub const LAST_OPAQUE_QUEUE: i32 = 2500;

/// Globals a forward pass may read that rsf-game has no value for and feeds as zero: fog off,
/// legacy lights and ambient black. A pass reading any other unfed global keeps the fallback.
/// docs/client/MATERIALS-XLATE.md § Forward.
pub const STAND_INS: &[&str] = &[
    "_HasVFog",
    "_SceneFogMode",
    "_SceneFogColor",
    "_SceneFogParams",
    "_CameraWS",
    "_FrustumRayCorners",
    "_DistanceParams",
    "_HeightParams",
    "_VolumeAttenuationDecay",
    "_VolumeWorldToLocal",
    "unity_FogColor",
    "unity_FogParams",
    "unity_LightColor",
    "unity_LightPosition",
    "unity_LightAtten",
    "unity_SpotDirection",
    "glstate_lightmodel_ambient",
];

#[derive(Debug, Clone, PartialEq)]
pub struct ForwardState {
    pub blend: BlendState,
    pub write_mask: ColorWrites,
    pub depth_write: bool,
    /// For this renderer's reversed depth.
    pub depth_compare: CompareFunction,
    pub queue: i32,
}

fn factor(unity: f32) -> Option<BlendFactor> {
    Some(match unity as i32 { // as-ok: enum number
        0 => BlendFactor::Zero,
        1 => BlendFactor::One,
        2 => BlendFactor::Dst,
        3 => BlendFactor::Src,
        4 => BlendFactor::OneMinusDst,
        5 => BlendFactor::SrcAlpha,
        6 => BlendFactor::OneMinusSrc,
        7 => BlendFactor::DstAlpha,
        8 => BlendFactor::OneMinusDstAlpha,
        9 => BlendFactor::SrcAlphaSaturated,
        10 => BlendFactor::OneMinusSrcAlpha,
        _ => return None,
    })
}

fn operation(unity: f32) -> Option<BlendOperation> {
    Some(match unity as i32 { // as-ok: enum number
        0 => BlendOperation::Add,
        1 => BlendOperation::Subtract,
        2 => BlendOperation::ReverseSubtract,
        3 => BlendOperation::Min,
        4 => BlendOperation::Max,
        _ => return None,
    })
}

/// Unity's test passes when the fragment is nearer; our depth grows towards the camera.
fn compare(unity: f32) -> Option<CompareFunction> {
    Some(match unity as i32 { // as-ok: enum number
        0 | 8 => CompareFunction::Always,
        1 => CompareFunction::Never,
        2 => CompareFunction::Greater,
        3 => CompareFunction::Equal,
        4 => CompareFunction::GreaterEqual,
        5 => CompareFunction::Less,
        6 => CompareFunction::NotEqual,
        7 => CompareFunction::LessEqual,
        _ => return None,
    })
}

fn write_mask(unity: f32) -> ColorWrites {
    let bits = unity as u32; // as-ok: bit mask
    let mut out = ColorWrites::empty();
    for (bit, channel) in [(8, ColorWrites::RED), (4, ColorWrites::GREEN), (2, ColorWrites::BLUE), (1, ColorWrites::ALPHA)] {
        if bits & bit != 0 {
            out |= channel;
        }
    }
    out
}

impl ForwardState {
    /// `float`: the material's value of a property (then the shader's default). Errors name
    /// the state this renderer has no equivalent for.
    pub fn of(s: &RenderState, float: &dyn Fn(&str) -> Option<f32>, queue: i32) -> Result<Self, String> {
        let v = |d: &rsf_assets::shader::Driven| d.resolve(float);
        let component = |src: f32, dst: f32| -> Result<BlendComponent, String> {
            let operation = operation(v(&s.blend_op)).ok_or_else(|| format!("blend op {}", v(&s.blend_op)))?;
            // Min and Max ignore the factors; wgpu wants them One.
            let fixed = matches!(operation, BlendOperation::Min | BlendOperation::Max);
            let f = |u: f32| if fixed { Some(BlendFactor::One) } else { factor(u) }.ok_or_else(|| format!("blend factor {u}"));
            Ok(BlendComponent {
                src_factor: f(src)?,
                dst_factor: f(dst)?,
                operation,
            })
        };
        Ok(Self {
            blend: BlendState {
                color: component(v(&s.src_blend), v(&s.dst_blend))?,
                alpha: component(v(&s.src_blend_alpha), v(&s.dst_blend_alpha))?,
            },
            write_mask: write_mask(v(&s.color_mask)),
            depth_write: v(&s.z_write) != 0.0,
            depth_compare: compare(v(&s.z_test)).ok_or_else(|| format!("depth test {}", v(&s.z_test)))?,
            queue,
        })
    }

    pub fn transparent(&self) -> bool {
        self.queue > LAST_OPAQUE_QUEUE
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rsf_assets::shader::Driven;

    fn constant(value: f32) -> Driven {
        Driven { value, property: None }
    }

    #[test]
    fn additive_pass_without_depth_write() -> Result<(), String> {
        let state = RenderState {
            src_blend: constant(5.0),
            dst_blend: constant(1.0),
            src_blend_alpha: constant(1.0),
            dst_blend_alpha: constant(1.0),
            color_mask: constant(14.0),
            z_test: constant(4.0),
            ..Default::default()
        };
        let f = ForwardState::of(&state, &|_| None, 3000)?;
        assert_eq!(f.blend.color.src_factor, BlendFactor::SrcAlpha);
        assert_eq!(f.blend.color.dst_factor, BlendFactor::One);
        assert_eq!(f.write_mask, ColorWrites::COLOR);
        assert_eq!((f.depth_write, f.depth_compare), (false, CompareFunction::GreaterEqual));
        assert!(f.transparent());
        Ok(())
    }

    #[test]
    fn material_floats_drive_the_state() -> Result<(), String> {
        let state = RenderState {
            src_blend: Driven { value: 1.0, property: Some("_SrcBlend".into()) },
            dst_blend: Driven { value: 0.0, property: Some("_DstBlend".into()) },
            src_blend_alpha: constant(1.0),
            color_mask: constant(15.0),
            z_write: Driven { value: 1.0, property: Some("_ZWrite".into()) },
            z_test: constant(4.0),
            ..Default::default()
        };
        let float = |n: &str| match n {
            "_SrcBlend" => Some(5.0),
            "_DstBlend" => Some(10.0),
            "_ZWrite" => Some(0.0),
            _ => None,
        };
        let f = ForwardState::of(&state, &float, 2000)?;
        assert_eq!(f.blend.color.dst_factor, BlendFactor::OneMinusSrcAlpha);
        assert!(!f.depth_write && !f.transparent());
        assert!(ForwardState::of(&RenderState { z_test: constant(11.0), ..state }, &float, 2000).is_err());
        Ok(())
    }
}
