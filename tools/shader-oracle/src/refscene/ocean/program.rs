//! One pass of the tessellated ocean shader as the client runs it: the VS/HS/DS/PS variants for
//! the enabled keywords, their DXBC and constant-buffer layouts, and the D3D11 program.

use crate::assets::Res;
use crate::d3d::device::Dx;
use crate::d3d::tess::TessProgram;
use rsf_assets::dxbc;
use rsf_assets::object::Value;
use rsf_assets::shader::params::{self, Layout};
use rsf_assets::shader::program::{Blob, Stage};
use rsf_assets::shader::variant;

pub const STAGES: [(Stage, &str); 4] = [
    (Stage::Vertex, "vs"),
    (Stage::Hull, "hs"),
    (Stage::Domain, "ds"),
    (Stage::Fragment, "ps"),
];

pub struct TessPass {
    pub program: TessProgram,
    pub layouts: [Layout; 4],
    codes: [Vec<u8>; 4],
    /// Every stage's variant matched the keywords exactly.
    pub exact: bool,
}

pub fn load(dx: &Dx, full: &Value<'_>, blob: &Blob, (sub, pass): (usize, usize), enabled: &[&str]) -> Res<TessPass> {
    let mut codes: Vec<Vec<u8>> = Vec::new();
    let mut layouts = Vec::new();
    let mut exact = true;
    for (stage, name) in STAGES {
        let sel = variant::select_in(full, sub, pass, stage, enabled).ok_or(format!("no {name} variant"))?;
        exact &= sel.exact;
        let code = blob
            .entry(sel.program.blob)
            .and_then(dxbc::find_container)
            .ok_or(format!("{name}: no DXBC"))?
            .to_vec();
        layouts.push(params::variant(full, sub, pass, stage, &sel.program, blob)?);
        codes.push(code);
    }
    let codes: [Vec<u8>; 4] = codes.try_into().map_err(|_| "stage count")?;
    Ok(TessPass {
        program: TessProgram::new(dx, [&codes[0], &codes[1], &codes[2], &codes[3]])?,
        layouts: layouts.try_into().map_err(|_| "stage count")?,
        codes,
        exact,
    })
}

impl TessPass {
    /// `<stem>-<stage>.asm`: disassembly annotated with field names and texture slots.
    pub fn write_asm(&self, dir: &std::path::Path, stem: &str) -> Res<()> {
        std::fs::create_dir_all(dir)?;
        for (((_, stage), code), layout) in STAGES.iter().zip(&self.codes).zip(&self.layouts) {
            let mut text = crate::report::annotate(&crate::d3d::fxc::disassemble(code)?, layout);
            for t in &layout.textures {
                text.push_str(&format!("// t{} s{} dim {} = {}\n", t.slot, t.sampler, t.dim, t.name));
            }
            std::fs::write(dir.join(format!("{stem}-{stage}.asm")), text)?;
        }
        Ok(())
    }
}
