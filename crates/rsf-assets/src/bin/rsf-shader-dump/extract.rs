//! `--extract`: a shader's D3D11 subprograms -> `.dxbc` files, RDEF/signature summaries and,
//! when the Windows SDK's fxc.exe is installed, its disassembly. Unity 2022 layout: the blob is
//! LZ4 segments per platform; segment 0 is a table of `(offset, length, segment)` per blob index,
//! `m_PlayerSubPrograms[tier][i].m_BlobIndex` picks a subprogram, whose bytes embed a DXBC
//! container after Unity's own header.

use rsf_assets::dxbc;
use rsf_assets::object::Value;
use rsf_assets::shader::Shader;
use std::error::Error;
use std::fmt::Write as _;
use std::path::{Path, PathBuf};

/// `ShaderCompilerPlatform` D3D11.
const PLATFORM_D3D11: i64 = 4;
/// Variants written per pass and stage at most.
const MAX_PER_STAGE: usize = 64;

pub struct Filter {
    /// Every one of these keywords must be in the variant.
    pub keywords: Vec<String>,
    pub pass: Option<usize>,
}

fn ints(v: Option<&Value<'_>>) -> Vec<i64> {
    v.and_then(Value::as_array)
        .unwrap_or_default()
        .iter()
        .filter_map(Value::as_i64)
        .collect()
}

/// The decompressed blob segments of the D3D11 platform.
fn segments(full: &Value<'_>) -> Result<Vec<Vec<u8>>, Box<dyn Error>> {
    let blob = full
        .get("compressedBlob")
        .and_then(Value::as_bytes)
        .ok_or("no compressedBlob")?;
    let p = ints(full.get("platforms"))
        .iter()
        .position(|&x| x == PLATFORM_D3D11)
        .ok_or("no D3D11 programs")?;
    let row = |k: &str| -> Vec<i64> {
        full.get(k)
            .and_then(Value::as_array)
            .and_then(|a| a.get(p))
            .map(|r| ints(Some(r)))
            .unwrap_or_default()
    };
    let (offs, clens, dlens) = (
        row("offsets"),
        row("compressedLengths"),
        row("decompressedLengths"),
    );
    let mut out = Vec::new();
    for ((o, c), d) in offs.iter().zip(&clens).zip(&dlens) {
        let src = blob
            .get(*o as usize..(*o + *c) as usize)
            .ok_or("segment past the blob")?;
        out.push(lz4_flex::block::decompress(src, *d as usize)?);
    }
    Ok(out)
}

/// The bytes of blob `index` through segment 0's entry table.
fn blob_entry(segs: &[Vec<u8>], index: usize) -> Option<&[u8]> {
    let t = segs.first()?;
    let u = |at: usize| {
        t.get(at..at + 4)
            .map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]) as usize)
    };
    let count = u(0)?;
    if index >= count {
        return None;
    }
    let e = 4 + index * 12;
    let (off, len, seg) = (u(e)?, u(e + 4)?, u(e + 8)?);
    segs.get(seg)?.get(off..off + len)
}

/// fxc.exe from the newest installed Windows 10/11 SDK.
pub(crate) fn find_fxc() -> Option<PathBuf> {
    let root = Path::new(r"C:\Program Files (x86)\Windows Kits\10\bin");
    let mut versions: Vec<PathBuf> = std::fs::read_dir(root)
        .ok()?
        .flatten()
        .map(|e| e.path())
        .collect();
    versions.sort();
    versions
        .into_iter()
        .rev()
        .map(|v| v.join("x64").join("fxc.exe"))
        .find(|p| p.is_file())
}

pub(crate) fn sanitize(name: &str) -> String {
    name.chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' {
                c
            } else {
                '_'
            }
        })
        .collect()
}

pub fn extract(
    meta: &Shader,
    full: &Value<'_>,
    f: &Filter,
    out: &Path,
) -> Result<(), Box<dyn Error>> {
    let segs = segments(full)?;
    let names = full
        .path("m_ParsedForm.m_KeywordNames")
        .and_then(Value::as_array)
        .unwrap_or_default();
    let dir = out.join(sanitize(&meta.name));
    std::fs::create_dir_all(&dir)?;
    let fxc = find_fxc();
    let mut index = format!("{}\n", meta.name);
    let mut written = 0;
    let subs = full
        .path("m_ParsedForm.m_SubShaders")
        .and_then(Value::as_array)
        .unwrap_or_default();
    for (si, sub) in subs.iter().enumerate() {
        let passes = sub
            .get("m_Passes")
            .and_then(Value::as_array)
            .unwrap_or_default();
        for (pi, pass) in passes
            .iter()
            .enumerate()
            .filter(|(i, _)| f.pass.is_none_or(|p| p == *i))
        {
            let pass_name = pass
                .path("m_State.m_Name")
                .and_then(Value::as_str)
                .unwrap_or("");
            for (stage, short) in [
                ("progVertex", "vs"),
                ("progHull", "hs"),
                ("progDomain", "ds"),
                ("progFragment", "ps"),
            ] {
                let tiers = pass
                    .path(&format!("{stage}.m_PlayerSubPrograms"))
                    .and_then(Value::as_array)
                    .unwrap_or_default();
                // Tiers repeat the same variants; the last non-empty one is what D3D11 PCs use.
                let Some(tier) = tiers
                    .iter()
                    .rev()
                    .filter_map(Value::as_array)
                    .find(|t| !t.is_empty())
                else {
                    continue;
                };
                if let Some(common) = pass.path(&format!("{stage}.m_CommonParameters")) {
                    let text = crate::params::describe(common, &crate::params::name_table(pass));
                    std::fs::write(dir.join(format!("s{si}p{pi}-{short}-params.txt")), text)?;
                }
                let mut n = 0;
                for e in tier {
                    let kw: Vec<&str> = ints(e.get("m_KeywordIndices"))
                        .iter()
                        .filter_map(|&k| names.get(k as usize).and_then(Value::as_str))
                        .collect();
                    if !f.keywords.iter().all(|w| kw.contains(&w.as_str())) || n >= MAX_PER_STAGE {
                        continue;
                    }
                    let Some(blob) = e.get("m_BlobIndex").and_then(Value::as_i64) else {
                        continue;
                    };
                    let Some(code) =
                        blob_entry(&segs, blob as usize).and_then(dxbc::find_container)
                    else {
                        continue;
                    };
                    let stem = format!("s{si}p{pi}-{short}-b{blob}");
                    let bin = dir.join(format!("{stem}.dxbc"));
                    std::fs::write(&bin, code)?;
                    let summary =
                        dxbc::describe(code).unwrap_or_else(|e| format!("unreadable: {e}"));
                    std::fs::write(
                        dir.join(format!("{stem}.txt")),
                        format!("pass {pass_name}\nkeywords {}\n{summary}", kw.join(" ")),
                    )?;
                    if let Some(fxc) = &fxc {
                        let asm = dir.join(format!("{stem}.asm"));
                        let ok = std::process::Command::new(fxc)
                            .arg("/nologo")
                            .arg("/dumpbin")
                            .arg("/Fc")
                            .arg(&asm)
                            .arg(&bin)
                            .output()
                            .is_ok_and(|o| o.status.success());
                        if !ok {
                            eprintln!("fxc failed on {}", bin.display());
                        }
                    }
                    let _ = writeln!(
                        index,
                        "{stem}\tpass {pi} {pass_name}\t{short}\t{}",
                        kw.join(" ")
                    );
                    n += 1;
                    written += 1;
                }
            }
        }
    }
    std::fs::write(dir.join("index.tsv"), &index)?;
    println!(
        "{written} subprograms -> {}{}",
        dir.display(),
        if fxc.is_some() {
            " (with fxc disassembly)"
        } else {
            " (no fxc.exe: .dxbc + .txt only)"
        }
    );
    Ok(())
}
