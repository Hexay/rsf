//! What a translated stage exposes, in engine-neutral terms. Binding numbers: README § Bindings.

/// WGSL binding of texture register `t<n>`.
pub const TEX_BASE: u32 = 100;
/// WGSL binding of sampler register `s<n>`.
pub const SAMP_BASE: u32 = 300;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StageKind {
    Vertex,
    Fragment,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Scalar {
    Float,
    Sint,
    Uint,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TexDim {
    D1,
    D2,
    D2Array,
    D3,
    Cube,
    CubeArray,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sample {
    Scalar(Scalar),
    Depth,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ResourceKind {
    /// `cb<n>`: a uniform block of `bytes` (an array of vec4 registers).
    CBuffer { bytes: u32 },
    Texture { dim: TexDim, sample: Sample, multisampled: bool },
    Sampler { comparison: bool },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Resource {
    pub kind: ResourceKind,
    /// The D3D register (`b`, `t` or `s` index).
    pub register: u32,
    /// The binding in the WGSL module; the SPIR-V module uses the resource's rank instead.
    pub binding: u32,
}

/// One entry-point input or output.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Io {
    pub location: u32,
    pub scalar: Scalar,
    pub components: u8,
}

/// One element of a stage's DXBC input signature.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Semantic {
    pub name: String,
    pub index: u32,
    /// The input register, which is the translated module's input location.
    pub register: u32,
}

/// The ISGN elements of a DXBC container (empty when it has none).
pub fn input_semantics(dxbc: &[u8]) -> Vec<Semantic> {
    let chunks = rsf_assets::dxbc::chunks(dxbc).unwrap_or_default();
    let Some((_, isgn)) = chunks.into_iter().find(|(tag, _)| tag == b"ISGN") else {
        return Vec::new();
    };
    rsf_assets::dxbc::parse_signature(isgn)
        .unwrap_or_default()
        .into_iter()
        .map(|e| Semantic {
            name: e.semantic,
            index: e.index,
            register: e.register,
        })
        .collect()
}

/// vkd3d's `OpName` of a bound resource: `cb<reg>_<id>`, `t<reg>`, `s<reg>`.
pub fn register(name: &str) -> Option<(char, u32)> {
    let (kind, rest) = if let Some(r) = name.strip_prefix("cb") {
        ('b', r)
    } else if let Some(r) = name.strip_prefix('t') {
        ('t', r)
    } else {
        ('s', name.strip_prefix('s')?)
    };
    let digits: String = rest.chars().take_while(char::is_ascii_digit).collect();
    Some((kind, digits.parse().ok()?))
}

/// The WGSL binding of a resource name.
pub fn wgsl_binding(name: &str) -> Option<u32> {
    let (kind, reg) = register(name)?;
    Some(match kind {
        'b' => reg,
        't' => TEX_BASE + reg,
        _ => SAMP_BASE + reg,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_map_to_registers() {
        assert_eq!(register("cb3_7"), Some(('b', 3)));
        assert_eq!(wgsl_binding("t12"), Some(112));
        assert_eq!(wgsl_binding("s0"), Some(300));
        assert_eq!(register("main"), None);
    }
}
