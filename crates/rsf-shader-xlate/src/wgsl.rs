//! Fixed-up SPIR-V -> naga IR -> WGSL text, with bindings renumbered by D3D register and the
//! stage's interface read off the IR.

use crate::interface::{Io, Resource, ResourceKind, Sample, Scalar, StageKind, TexDim, wgsl_binding};
use naga::valid::{Capabilities, ValidationFlags, Validator};

pub struct Reflected {
    pub kind: StageKind,
    /// Sorted by WGSL binding.
    pub resources: Vec<Resource>,
    pub inputs: Vec<Io>,
    pub outputs: Vec<Io>,
    pub module: naga::Module,
}

fn scalar(k: naga::ScalarKind) -> Scalar {
    match k {
        naga::ScalarKind::Sint => Scalar::Sint,
        naga::ScalarKind::Uint => Scalar::Uint,
        _ => Scalar::Float,
    }
}

fn io(module: &naga::Module, ty: naga::Handle<naga::Type>, binding: Option<&naga::Binding>, out: &mut Vec<Io>) {
    let location = match binding {
        Some(naga::Binding::Location { location, .. }) => Some(*location),
        _ => None,
    };
    match (&module.types[ty].inner, location) {
        (naga::TypeInner::Struct { members, .. }, _) => {
            for m in members {
                io(module, m.ty, m.binding.as_ref(), out);
            }
        }
        (naga::TypeInner::Scalar(s), Some(location)) => out.push(Io {
            location,
            scalar: scalar(s.kind),
            components: 1,
        }),
        (naga::TypeInner::Vector { size, scalar: s }, Some(location)) => out.push(Io {
            location,
            scalar: scalar(s.kind),
            components: *size as u8,
        }),
        _ => {}
    }
}

fn resource_kind(name: &str, inner: &naga::TypeInner) -> Result<ResourceKind, String> {
    Ok(match inner {
        naga::TypeInner::Struct { span, .. } => ResourceKind::CBuffer { bytes: *span },
        naga::TypeInner::Image { dim, arrayed, class } => {
            let dim = match (dim, arrayed) {
                (naga::ImageDimension::D1, _) => TexDim::D1,
                (naga::ImageDimension::D2, false) => TexDim::D2,
                (naga::ImageDimension::D2, true) => TexDim::D2Array,
                (naga::ImageDimension::D3, _) => TexDim::D3,
                (naga::ImageDimension::Cube, false) => TexDim::Cube,
                (naga::ImageDimension::Cube, true) => TexDim::CubeArray,
            };
            let (sample, multisampled) = match class {
                naga::ImageClass::Sampled { kind, multi } => (Sample::Scalar(scalar(*kind)), *multi),
                naga::ImageClass::Depth { multi } => (Sample::Depth, *multi),
                other => return Err(format!("{name}: image class {other:?}")),
            };
            ResourceKind::Texture {
                dim,
                sample,
                multisampled,
            }
        }
        naga::TypeInner::Sampler { comparison } => ResourceKind::Sampler {
            comparison: *comparison,
        },
        other => return Err(format!("{name}: bound global of type {other:?}")),
    })
}

/// WGSL has no isNan (vkd3d uses it for D3D's ftoi, NaN -> 0): spelled `x != x`.
fn nan_to_ne(f: &mut naga::Function) {
    for (_, e) in f.expressions.iter_mut() {
        if let naga::Expression::Relational {
            fun: naga::RelationalFunction::IsNan,
            argument,
        } = *e
        {
            *e = naga::Expression::Binary {
                op: naga::BinaryOperator::NotEqual,
                left: argument,
                right: argument,
            };
        }
    }
}

/// Parses legalized SPIR-V, moves every resource to `group` at its register's binding, and
/// reflects the interface.
pub fn reflect(spirv: &[u32], group: u32) -> Result<Reflected, String> {
    let opts = naga::front::spv::Options {
        // vkd3d emits D3D clip space, which is WGSL's too.
        adjust_coordinate_space: false,
        strict_capabilities: false,
        block_ctx_dump_prefix: None,
    };
    let mut module = naga::front::spv::parse_u8_slice(&crate::spirv::bytes(spirv), &opts)
        .map_err(|e| format!("spv-in: {e:?}"))?;
    module.functions.iter_mut().for_each(|(_, f)| nan_to_ne(f));
    module.entry_points.iter_mut().for_each(|e| nan_to_ne(&mut e.function));
    let mut resources = Vec::new();
    let types = module.types.clone();
    for (_, var) in module.global_variables.iter_mut() {
        let Some(b) = var.binding.as_mut() else { continue };
        let name = var.name.clone().unwrap_or_default();
        let (Some(binding), Some((_, register))) = (wgsl_binding(&name), crate::interface::register(&name))
        else {
            return Err(format!("bound global {name:?} is not a D3D register"));
        };
        b.group = group;
        b.binding = binding;
        resources.push(Resource {
            kind: resource_kind(&name, &types[var.ty].inner)?,
            register,
            binding,
        });
    }
    resources.sort_by_key(|r| r.binding);
    let ep = module.entry_points.first().ok_or("no entry point")?;
    let kind = match ep.stage {
        naga::ShaderStage::Vertex => StageKind::Vertex,
        naga::ShaderStage::Fragment => StageKind::Fragment,
        other => return Err(format!("{other:?} stage")),
    };
    let (mut inputs, mut outputs) = (Vec::new(), Vec::new());
    for a in &ep.function.arguments {
        io(&module, a.ty, a.binding.as_ref(), &mut inputs);
    }
    if let Some(r) = &ep.function.result {
        io(&module, r.ty, r.binding.as_ref(), &mut outputs);
    }
    Ok(Reflected {
        kind,
        resources,
        inputs,
        outputs,
        module,
    })
}

fn validate(module: &naga::Module, source: &str) -> Result<naga::valid::ModuleInfo, String> {
    Validator::new(ValidationFlags::all(), Capabilities::all())
        .validate(module)
        .map_err(|e| e.emit_to_string(source))
}

/// WGSL text of a reflected module, checked by parsing it back (what wgpu will do with it).
pub fn write(module: &naga::Module) -> Result<String, String> {
    let info = validate(module, "").map_err(|e| format!("validate: {e}"))?;
    let wgsl = naga::back::wgsl::write_string(module, &info, naga::back::wgsl::WriterFlags::empty())
        .map_err(|e| format!("wgsl-out: {e:?}"))?;
    let back = naga::front::wgsl::parse_str(&wgsl).map_err(|e| format!("wgsl-in: {}", e.emit_to_string(&wgsl)))?;
    validate(&back, &wgsl).map_err(|e| format!("revalidate: {e}"))?;
    Ok(wgsl)
}
