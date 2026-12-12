//! Writes every TMP_FontAsset of the client install as `<stem>.json`, plus `index.json` and
//! `tmp-settings.json`, for the text-layout oracle (rsf_assets::tmpfont). The output is asset
//! data: keep it under `out/`.
//! Usage: rsf-assets-tmpfont [--out <dir>]   (default out/uioracle/fonts)

use rsf_assets::tmpfont::{Fonts, settings};
use rsf_assets::{Library, Resolver, Value, install};
use serde_json::{Value as Json, json};
use std::error::Error;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("rsf-assets-tmpfont: {e}");
            ExitCode::FAILURE
        }
    }
}

fn write(dir: &Path, stem: &str, v: &Json) -> Result<(), Box<dyn Error>> {
    let path = dir.join(format!("{stem}.json"));
    std::fs::write(&path, serde_json::to_string(v)?).map_err(|e| format!("{}: {e}", path.display()))?;
    Ok(())
}

fn run() -> Result<(), Box<dyn Error>> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let out = match args.iter().position(|a| a == "--out") {
        Some(i) => PathBuf::from(args.get(i + 1).ok_or("--out needs a directory")?),
        None => PathBuf::from("out/uioracle/fonts"),
    };
    let dir = install::client_bundles().ok_or("no Rust client install found (Steam app 252490)")?;
    std::fs::create_dir_all(&out)?;
    let lib = Library::open_dir(&dir)?;
    let res = Resolver::new(&lib);
    let fonts = Fonts::find(&res)?;

    let mut index = Vec::new();
    for f in &fonts.list {
        let (glyphs, characters) = (f.count("m_GlyphTable"), f.count("m_CharacterTable"));
        write(&out, &f.stem, &fonts.export(f)?)?;
        println!(
            "{}: {glyphs} glyphs, {characters} characters, {} pair records, {} fallbacks, version {:?}{}",
            f.name,
            f.count("m_FontFeatureTable.m_GlyphPairAdjustmentRecords"),
            f.count("m_FallbackFontAssetTable"),
            f.field("m_Version").and_then(Value::as_str).unwrap_or(""),
            if f.duplicate { format!(" (name seen before: written as {})", f.stem) } else { String::new() },
        );
        index.push(json!({
            "stem": f.stem,
            "name": f.name,
            "bundle": fonts.bundle(&lib, &dir, f),
            "glyphs": glyphs,
            "characters": characters,
        }));
    }
    index.sort_by(|a, b| a["stem"].as_str().cmp(&b["stem"].as_str()));
    write(&out, "index", &Json::Array(index))?;

    let settings = match settings::export(&fonts) {
        Ok(v) => write(&out, "tmp-settings", &v).map(|()| "written".to_string())?,
        Err(e) => format!("not written ({e})"),
    };
    println!(
        "{} font assets -> {} ({} under a suffixed stem); tmp-settings.json {settings}",
        fonts.list.len(),
        out.display(),
        fonts.list.iter().filter(|f| f.duplicate).count(),
    );
    Ok(())
}
