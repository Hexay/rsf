//! A material run's `report.md` and its PS disassembly annotated with field names (`ps.asm`),
//! both under the run's output directory (out/ only: they contain Facepunch's bytecode).

use crate::assets::Res;
use crate::diff;
use crate::ours::surface::Ours;
use crate::reference::Reference;
use crate::run::Outcome;
use crate::values::Source;
use rsf_assets::shader::params::Layout;
use std::fmt::Write as _;
use std::path::Path;

/// Appends `// cbS[k] = field, ...` to every line that reads constant registers.
pub fn annotate(text: &str, layout: &Layout) -> String {
    let mut out = String::with_capacity(text.len() * 2);
    for line in text.lines() {
        out.push_str(line);
        let mut names = Vec::new();
        let mut s = line;
        while let Some(at) = s.find("cb") {
            s = &s[at + 2..];
            let digits: String = s.chars().take_while(char::is_ascii_digit).collect();
            let Ok(slot) = digits.parse::<i32>() else {
                continue;
            };
            let Some(open) = s.find('[') else { break };
            let inner: String = s[open + 1..]
                .chars()
                .take_while(char::is_ascii_digit)
                .collect();
            let swizzle: String = s[open..]
                .split_once("].")
                .map(|(_, rest)| rest.chars().take_while(|c| "xyzw".contains(*c)).collect())
                .unwrap_or_else(|| "xyzw".into());
            let (Ok(reg), Some(cb)) = (inner.parse::<u32>(), layout.cbuffer_at(slot)) else {
                continue;
            };
            for c in "xyzw".chars().filter(|c| swizzle.contains(*c)) {
                let at = reg * 16 + 4 * "xyzw".find(c).unwrap_or(0) as u32;
                if let Some(f) = cb.field_at(at) {
                    let n = format!("cb{slot}[{reg}].{c}={}", f.name);
                    if !names.contains(&n) {
                        names.push(n);
                    }
                }
            }
        }
        if !names.is_empty() {
            let _ = write!(out, "  // {}", names.join(", "));
        }
        out.push('\n');
    }
    out
}

pub fn write(
    dir: &Path,
    o: &Outcome,
    r: &Reference,
    ours: &Ours,
    enabled: &[&str],
    dx_adapter: &str,
    wgpu_adapter: &str,
) -> Res<()> {
    std::fs::create_dir_all(dir)?;
    std::fs::write(dir.join("ps.asm"), annotate(&r.ps_text, &r.ps_layout))?;
    std::fs::write(dir.join("vs.asm"), annotate(&r.vs_text, &r.vs_layout))?;
    let mut s = String::new();
    let _ = writeln!(s, "# {} ({})\n", o.material, o.shader);
    let _ = writeln!(s, "D3D11: {dx_adapter}; wgpu: {wgpu_adapter}\n");
    let _ = writeln!(s, "Enabled keywords: {}\n", enabled.join(" "));
    let _ = writeln!(s, "G-buffer layout: {}\n", o.layout);
    for (stage, sel) in [("VS", &r.vs), ("PS", &r.ps)] {
        let _ = writeln!(
            s,
            "- {stage} blob {} ({}): [{}]{}{}",
            sel.program.blob,
            if sel.exact { "exact" } else { "closest" },
            sel.program.keywords.join(" "),
            if sel.missing.is_empty() {
                String::new()
            } else {
                format!(" missing {:?}", sel.missing)
            },
            if sel.extra.is_empty() {
                String::new()
            } else {
                format!(" extra {:?}", sel.extra)
            },
        );
    }
    let _ = writeln!(
        s,
        "\n## Diff (abs error; heatmaps `<term>-heat.png`, white = {})\n",
        diff::HEAT_FULL
    );
    let _ = writeln!(s, "{}", diff::HEADER);
    for (n, d) in &o.terms {
        let _ = writeln!(s, "{}", diff::row(n, d));
    }
    let _ = writeln!(s, "\nWorst pixel per term (x, y: reference vs ours):\n");
    for (n, d) in &o.terms {
        let (x, y, a, b) = d.worst;
        let _ = writeln!(s, "- {n}: ({x}, {y}) {a:?} vs {b:?}");
    }
    let _ = writeln!(s, "\n## Constant-buffer fields the variant reads\n");
    for want in [
        Source::Material,
        Source::MaterialRaw,
        Source::Texture,
        Source::Default,
        Source::Global,
        Source::Zero,
    ] {
        for (stage, name, src, val) in r.reads.iter().filter(|x| x.2 == want) {
            let _ = writeln!(s, "- {stage:?} `{name}` {src:?} = {val:?}");
        }
    }
    let _ = writeln!(s, "\n## Textures (reference side)\n");
    for (slot, name, how) in &r.textures {
        let _ = writeln!(s, "- t{slot} `{name}`: {how}");
    }
    let _ = writeln!(s, "\n## rsf-game mapping\n");
    let _ = writeln!(
        s,
        "- family {:?}, flags {:#010x}, layers {}, detail {}",
        ours.surface.family,
        ours.flags,
        ours.surface.layers.len(),
        ours.surface.detail.is_some()
    );
    for l in &ours.surface.layers {
        let _ = writeln!(s, "  - layer {l:?}");
    }
    let _ = writeln!(s, "- unconsumed: {:?}", ours.unconsumed);
    if !ours.load_errors.is_empty() {
        let _ = writeln!(s, "- texture load errors: {:?}", ours.load_errors);
    }
    std::fs::write(dir.join("report.md"), s)?;
    Ok(())
}
