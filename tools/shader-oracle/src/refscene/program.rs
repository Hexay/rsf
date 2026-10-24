//! One shader pass as the client runs it: the variant for a keyword set, its DXBC, the D3D11
//! program, its constant-buffer/texture layouts, and which outputs are float targets.

use crate::assets::Res;
use crate::d3d::device::Dx;
use crate::d3d::draw::ps_targets;
use crate::d3d::pipeline::Program;
use rsf_assets::dxbc;
use rsf_assets::object::Value;
use rsf_assets::shader::params::{self, Layout};
use rsf_assets::shader::program::{Blob, Stage};
use rsf_assets::shader::variant::{self, Selection};

pub struct PassProgram {
    pub program: Program,
    pub vs: Selection,
    pub ps: Selection,
    pub vs_layout: Layout,
    pub ps_layout: Layout,
    /// Per output register: float target (bound) or not.
    pub targets: Vec<bool>,
}

pub fn load(
    dx: &Dx,
    full: &Value<'_>,
    (sub, pass): (usize, usize),
    enabled: &[&str],
) -> Res<PassProgram> {
    let blob = Blob::d3d11(full)?;
    let pick = |st| variant::select_in(full, sub, pass, st, enabled).ok_or("stage has no variants");
    let (vs, ps) = (pick(Stage::Vertex)?, pick(Stage::Fragment)?);
    let code = |s: &Selection| -> Res<Vec<u8>> {
        Ok(blob
            .entry(s.program.blob)
            .and_then(dxbc::find_container)
            .ok_or("no DXBC")?
            .to_vec())
    };
    let (vs_code, ps_code) = (code(&vs)?, code(&ps)?);
    Ok(PassProgram {
        program: Program::new(dx, &vs_code, &ps_code)?,
        vs_layout: params::variant(full, sub, pass, Stage::Vertex, &vs.program, &blob)?,
        ps_layout: params::variant(full, sub, pass, Stage::Fragment, &ps.program, &blob)?,
        targets: ps_targets(&ps_code)?,
        vs,
        ps,
    })
}

/// `(sub-shader, pass)` of the first pass whose name or `LightMode` tag is `want`.
pub fn find_pass(sh: &rsf_assets::shader::Shader, want: &str) -> Option<(usize, usize)> {
    sh.sub_shaders.iter().enumerate().find_map(|(si, s)| {
        s.passes
            .iter()
            .position(|p| {
                p.name == want
                    || p.tags.iter().any(|(k, v)| {
                        k.eq_ignore_ascii_case("LightMode") && v.eq_ignore_ascii_case(want)
                    })
            })
            .map(|pi| (si, pi))
    })
}
