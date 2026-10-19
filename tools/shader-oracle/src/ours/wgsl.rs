//! Our side's WGSL, assembled at run time from rsf-game's production WESL (read from disk, not
//! edited): `rust_surface_bindings` and `rust_surface_layers` verbatim minus imports, and the
//! surface-building part of `rust_surface.wesl`'s fragment (from `var uv0` to `apply_layers`)
//! spliced into the oracle entry (`surface.wgsl`). Bevy names are rebound to oracle stand-ins;
//! any Bevy token left afterwards means the production shader changed shape, and the run stops.

use crate::assets::Res;
use std::path::PathBuf;

pub fn shader_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../crates/rsf-game/assets/shaders")
}

fn read(name: &str) -> Res<String> {
    let p = shader_dir().join(name);
    std::fs::read_to_string(&p).map_err(|e| format!("{}: {e}", p.display()).into())
}

/// Drops `import ...;` statements (they may span lines).
fn strip_imports(src: &str) -> String {
    let mut out = String::with_capacity(src.len());
    let mut rest = src;
    while let Some(at) = rest.find("import ") {
        let line_start = rest[..at].rfind('\n').map_or(0, |i| i + 1);
        if !rest[line_start..at].trim().is_empty() {
            out.push_str(&rest[..at + 7]);
            rest = &rest[at + 7..];
            continue;
        }
        out.push_str(&rest[..line_start]);
        let end = rest[at..].find(';').map_or(rest.len(), |e| at + e + 1);
        rest = &rest[end..];
    }
    out.push_str(rest);
    out
}

/// Removes WESL `@if(...)` attributes, keeping their blocks (the oracle mesh has UVs A/B and
/// vertex colours, the features rsf-game's meshes carry).
fn drop_conditionals(src: &str) -> String {
    let mut out = String::new();
    let mut rest = src;
    while let Some(at) = rest.find("@if(") {
        out.push_str(&rest[..at]);
        let close = rest[at..].find(')').map_or(rest.len(), |e| at + e + 1);
        rest = &rest[close..];
    }
    out.push_str(rest);
    out
}

const REBIND: &[(&str, &str)] = &[
    ("@group(constants::MATERIAL_BIND_GROUP)", "@group(2)"),
    ("pbr_bindings::base_color_sampler", "oracle_sampler"),
    ("pbr_bindings::base_color_texture", "base_color_texture"),
    ("pbr_bindings::material.base_color", "oracle.base_color"),
    ("pbr_input.material.uv_transform", "oracle.uv_transform"),
    ("view.mip_bias", "0.0"),
];

fn rebind(mut s: String) -> Res<String> {
    for (from, to) in REBIND {
        s = s.replace(from, to);
    }
    for token in ["::", "pbr_", "view."] {
        if let Some(at) = s.find(token) {
            let line = s[..at].lines().count();
            return Err(format!(
                "production WESL changed: {token:?} left at assembled line {line}: update ours/wgsl.rs REBIND"
            )
            .into());
        }
    }
    Ok(s)
}

/// The fragment's surface block: `var uv0 = ...` through `apply_layers(...);`.
fn surface_block(src: &str) -> Res<String> {
    let start = src
        .find("var uv0")
        .ok_or("rust_surface.wesl: no `var uv0`")?;
    let end_marker = "apply_layers(&s, vc, uvs);";
    let end = src
        .find(end_marker)
        .ok_or("rust_surface.wesl: no apply_layers call")?
        + end_marker.len();
    Ok(drop_conditionals(&src[start..end]))
}

/// The full module for the RustSurface families (Standard, Blend 4-Way, Blend Layer, ...).
pub fn surface_module() -> Res<String> {
    let entry = include_str!("surface.wgsl");
    let bindings = strip_imports(&read("rust_surface_bindings.wesl")?);
    let layers = strip_imports(&read("rust_surface_layers.wesl")?);
    let block = surface_block(&read("rust_surface.wesl")?)?;
    let module = entry
        .replace("//#BINDINGS", &bindings)
        .replace("//#LAYERS", &layers)
        .replace("//#SURFACE", &block);
    rebind(module)
}

/// `(name, text)` of every top-level `fn` in `src` (a `fn` at column 0 through its closing brace).
fn functions(src: &str) -> Vec<(String, std::ops::Range<usize>)> {
    let mut out = Vec::new();
    let mut at = 0;
    let next = |from: usize| -> Option<usize> {
        if from == 0 && src.starts_with("fn ") {
            return Some(0);
        }
        src[from..].find("\nfn ").map(|i| from + i + 1)
    };
    while let Some(i) = next(at) {
        let name: String = src[i + 3..]
            .chars()
            .take_while(|c| c.is_alphanumeric() || *c == '_')
            .collect();
        let Some(open) = src[i..].find('{').map(|o| i + o) else {
            break;
        };
        let mut depth = 0;
        let mut end = src.len();
        for (k, c) in src[open..].char_indices() {
            match c {
                '{' => depth += 1,
                '}' => {
                    depth -= 1;
                    if depth == 0 {
                        end = open + k + 1;
                        break;
                    }
                }
                _ => {}
            }
        }
        out.push((name, i..end));
        at = end;
    }
    out
}

/// Replaces the module's functions by the same-named ones in `overrides` (others are appended):
/// how a proposed formula is tested before rsf-game adopts it.
/// Lines `// replace: <old> => <new>` first substitute text (for code inside the spliced
/// fragment block, which has no function to replace).
pub fn apply_overrides(module: &str, overrides: &str) -> String {
    let mut out = module.to_string();
    for line in overrides.lines() {
        if let Some((old, new)) = line
            .trim()
            .strip_prefix("// replace:")
            .and_then(|r| r.split_once(" => "))
        {
            out = out.replace(old.trim(), new.trim());
        }
    }
    for (name, r) in functions(overrides) {
        let text = &overrides[r];
        match functions(&out).into_iter().find(|(n, _)| *n == name) {
            Some((_, old)) => out.replace_range(old, text),
            None => {
                out.push('\n');
                out.push_str(text);
                out.push('\n');
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    #[test]
    fn overrides_replace_by_name() {
        let m = "fn a() -> f32 { return 1.0; }\nfn b() { if true { } }\n";
        let o = "fn b() { return; }\nfn c() {}\n";
        let r = apply_overrides(m, o);
        assert!(r.contains("fn b() { return; }") && !r.contains("if true"));
        assert!(r.contains("fn a()") && r.contains("fn c() {}"));
    }

    use super::*;

    #[test]
    fn imports_and_conditionals_go() {
        let s = "import a::{b,\n c};\nfn f() {}\nlet x = 1; // import inside\n";
        assert_eq!(
            strip_imports(s),
            "\nfn f() {}\nlet x = 1; // import inside\n"
        );
        assert_eq!(drop_conditionals("@if(A) {\n x = 1;\n}"), " {\n x = 1;\n}");
    }

    #[test]
    fn production_shaders_assemble() {
        let m = surface_module().unwrap_or_else(|e| panic!("{e}"));
        assert!(m.contains("fn apply_layers"));
        if let Err(e) = wgpu::naga::front::wgsl::parse_str(&m) {
            panic!("{}", e.emit_to_string(&m));
        }
    }
}
