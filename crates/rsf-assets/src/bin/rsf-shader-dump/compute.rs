//! `--compute <name>`: a ComputeShader's whole value tree (`structure.txt`: kernels, constant
//! buffers, resource bindings) and every DXBC kernel blob in it, disassembled with fxc when the
//! Windows SDK is installed. Blobs are found by content, so the variant layout needs no decoder.

use rsf_assets::object::{self, Value};
use rsf_assets::{Resolver, dxbc};
use std::error::Error;
use std::fmt::Write as _;
use std::path::Path;

/// Unity's ComputeShader class id.
const CLASS_COMPUTE: i32 = 72;

/// Dumps the ComputeShader named `name`; when none matches exactly, lists the names containing
/// it (case-insensitive) with their section.
pub fn find_and_dump(res: &Resolver<'_>, name: &str, out: &Path) -> Result<(), Box<dyn Error>> {
    let needle = name.to_ascii_lowercase();
    let mut similar = Vec::new();
    for id in res.ids() {
        let Ok(s) = res.section(id) else { continue };
        for o in s.sf.objects.iter().filter(|o| o.class_id == CLASS_COMPUTE) {
            let Ok(full) = object::read(&s.data, &s.sf, o) else {
                continue;
            };
            let n = full.get("m_Name").and_then(Value::as_str).unwrap_or("");
            if n == name {
                return dump(name, &full, out);
            }
            if n.to_ascii_lowercase().contains(&needle) {
                similar.push(format!("{n}\t{}:{}", s.name, o.path_id));
            }
        }
    }
    for line in &similar {
        println!("{line}");
    }
    Err(format!("no ComputeShader named {name:?} ({} containing it listed)", similar.len()).into())
}

fn dump(name: &str, full: &Value<'_>, out: &Path) -> Result<(), Box<dyn Error>> {
    let dir = out.join(crate::extract::sanitize(name));
    std::fs::create_dir_all(&dir)?;
    let mut text = String::new();
    let mut blobs = Vec::new();
    walk(full, "", 0, &mut text, &mut blobs);
    std::fs::write(dir.join("structure.txt"), &text)?;
    let fxc = crate::extract::find_fxc();
    for (path, code) in &blobs {
        let stem = crate::extract::sanitize(path);
        let bin = dir.join(format!("{stem}.dxbc"));
        std::fs::write(&bin, code)?;
        let summary = dxbc::describe(code).unwrap_or_else(|e| format!("unreadable: {e}"));
        std::fs::write(dir.join(format!("{stem}.txt")), summary)?;
        if let Some(fxc) = &fxc {
            let ok = std::process::Command::new(fxc)
                .args(["/nologo", "/dumpbin", "/Fc"])
                .arg(dir.join(format!("{stem}.asm")))
                .arg(&bin)
                .output()
                .is_ok_and(|o| o.status.success());
            if !ok {
                eprintln!("fxc failed on {}", bin.display());
            }
        }
    }
    println!("{} kernel blobs -> {}", blobs.len(), dir.display());
    Ok(())
}

fn walk<'a>(
    v: &Value<'a>,
    path: &str,
    depth: usize,
    out: &mut String,
    blobs: &mut Vec<(String, &'a [u8])>,
) {
    let pad = "  ".repeat(depth);
    match v {
        Value::Map(m) => {
            for (k, c) in m {
                let _ = writeln!(out, "{pad}{k}{}", leaf(c));
                walk(c, &format!("{path}.{k}"), depth + 1, out, blobs);
            }
        }
        Value::Array(a) if a.iter().all(|x| !matches!(x, Value::Map(_) | Value::Array(_))) => {}
        Value::Array(a) => {
            for (i, c) in a.iter().enumerate() {
                let _ = writeln!(out, "{pad}[{i}]{}", leaf(c));
                walk(c, &format!("{path}[{i}]"), depth + 1, out, blobs);
            }
        }
        Value::Bytes(b) => {
            if let Some(code) = dxbc::find_container(b) {
                blobs.push((path.trim_start_matches('.').to_string(), code));
            }
        }
        _ => {}
    }
}

fn leaf(v: &Value<'_>) -> String {
    match v {
        Value::Int(i) => format!(" = {i}"),
        Value::Float(f) => format!(" = {f}"),
        Value::Bool(b) => format!(" = {b}"),
        Value::Str(s) => format!(" = {s:?}"),
        Value::Bytes(b) => format!(" = <{} bytes>", b.len()),
        Value::Pptr(f, p) => format!(" = pptr({f},{p})"),
        Value::Array(a) if a.iter().all(|x| !matches!(x, Value::Map(_) | Value::Array(_))) => {
            let items: Vec<String> = a.iter().take(32).map(|x| leaf(x)).collect();
            format!(" = [{}]{}", a.len(), items.concat())
        }
        Value::Array(a) => format!(": array({})", a.len()),
        Value::Map(_) => ":".into(),
    }
}
