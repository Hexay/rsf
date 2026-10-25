//! `scan --export <dir>`: every dumped draw of an export identified (shader, sub-shader, pass)
//! with chosen constants by name (`--field`) and by raw register (`--reg ps:cb0:299`), e.g. a
//! foliage draw's `_BaseColor`. One line per draw.

use super::identify;
use super::model::DrawDir;
use crate::assets::Res;
use std::path::Path;

/// `stage:cbN:register` -> (stage, slot, register).
pub fn parse_reg(s: &str) -> Res<(String, u32, u32)> {
    let mut it = s.split(':');
    let (Some(st), Some(cb), Some(r)) = (it.next(), it.next(), it.next()) else {
        return Err(format!("--reg {s}: want stage:cbN:register").into());
    };
    let slot = cb.trim_start_matches("cb").parse()?;
    Ok((st.to_string(), slot, r.parse()?))
}

fn reg_value(dd: &DrawDir, (stage, slot, reg): &(String, u32, u32)) -> Res<Option<[f32; 4]>> {
    let cbs = dd.cbuffers(stage)?;
    let Some((_, bytes)) = cbs.iter().find(|(s, _)| s == slot) else {
        return Ok(None);
    };
    let at = *reg as usize * 16;
    Ok(bytes.get(at..at + 16).map(|b| {
        [0, 1, 2, 3]
            .map(|i| f32::from_le_bytes([b[4 * i], b[4 * i + 1], b[4 * i + 2], b[4 * i + 3]]))
    }))
}

pub fn run(
    res_open: impl FnOnce() -> Res<rsf_assets::Library>,
    export: &Path,
    filter: &str,
    fields: &[String],
    regs: &[(String, u32, u32)],
    with_consts: bool,
) -> Res<bool> {
    let lib = res_open()?;
    let res = rsf_assets::Resolver::new(&lib);
    let mut dirs = Vec::new();
    for sub in ["draws", "consts"].into_iter().take(1 + with_consts as usize) {
        let Ok(rd) = std::fs::read_dir(export.join(sub)) else {
            continue;
        };
        dirs.extend(
            rd.filter_map(|e| e.ok().map(|e| e.path()))
                .filter(|p| p.join("draw.json").is_file()),
        );
    }
    dirs.sort();
    for dir in dirs {
        let dd = DrawDir::load(&dir)?;
        let d = &dd.draw;
        let code = |s: &str| d.stages.get(s).map(|st| dd.bytes(&st.code)).transpose();
        let (vs, ps) = (
            code("vs")?.unwrap_or_default(),
            code("ps")?.unwrap_or_default(),
        );
        let mut line = format!(
            "eid {} ({} idx x{})",
            d.eid,
            d.num_indices,
            d.num_instances.max(1)
        );
        match identify::find(&res, None, filter, &vs, &ps)? {
            Some(id) => {
                line += &format!(": {} sub {} pass {}", id.shader, id.sub, id.pass);
                let mut named = Vec::new();
                for (layout, stage) in [(&id.ps, "ps"), (&id.vs, "vs")] {
                    if let Some(l) = layout {
                        named.extend(identify::named_values(l, &dd.cbuffers(stage)?));
                    }
                }
                for (n, v) in named.iter().filter(|(n, _)| fields.iter().any(|f| f == n)) {
                    line += &format!(" | {n} = {v:?}");
                }
            }
            None => line += ": not identified",
        }
        for r in regs {
            if let Some(v) = reg_value(&dd, r)? {
                line += &format!(" | {}:cb{}[{}] = {v:?}", r.0, r.1, r.2);
            }
        }
        println!("{line}");
    }
    Ok(true)
}
