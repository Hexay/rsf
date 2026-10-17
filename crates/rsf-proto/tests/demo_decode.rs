//! Client demos (`.dem`, build unknown): every Entities packet decodes. Byte identity and unknown fields
//! are reported, not asserted, since the recording build may differ from the schema's.

mod support;

use std::path::PathBuf;

use rsf_proto::Limits;

fn demo_files() -> Result<Vec<PathBuf>, String> {
    let spec = std::env::var("RSF_PROTO_DEMOS")
        .map_err(|_| "RSF_PROTO_DEMOS is not set (a .dem file or a dir of them)".to_string())?;
    let path = PathBuf::from(&spec);
    if path.is_file() {
        return Ok(vec![path]);
    }
    let mut files: Vec<PathBuf> = std::fs::read_dir(&path)
        .map_err(|e| format!("{spec}: {e}"))?
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.extension().is_some_and(|x| x == "dem"))
        .collect();
    files.sort();
    if files.is_empty() {
        Err(format!("{spec}: no .dem files"))
    } else {
        Ok(files)
    }
}

#[test]
#[ignore = "needs RSF_PROTO_DEMOS=<.dem or dir>; run `task proto:gate`"]
fn demo_entities_decode() -> Result<(), String> {
    let mut errors = Vec::new();
    for file in demo_files()? {
        let data = std::fs::read(&file).map_err(|e| format!("{}: {e}", file.display()))?;
        let packets = support::demo_entities(&data)?;
        let (mut exact, mut unknown, mut decoded) = (0usize, 0u32, 0usize);
        for (i, bytes) in packets.iter().enumerate() {
            match support::decode(bytes, false, Limits::NONE) {
                Ok(d) => {
                    decoded += 1;
                    unknown += d.unknown_fields;
                    match support::round_trip(&d.entity) {
                        Ok(out) if out == *bytes => exact += 1,
                        Ok(out) if decoded == 1 => {
                            let at = support::first_diff(bytes, &out);
                            eprintln!(
                                "first non-exact packet {i} ({} vs {} bytes) at {at}:\n  demo: {}\n  ours: {}",
                                bytes.len(),
                                out.len(),
                                support::hex_around(bytes, at),
                                support::hex_around(&out, at)
                            );
                        }
                        _ => {}
                    }
                }
                Err(e) => errors.push(format!(
                    "{} packet {i}: {e} (Entity fields failing alone: {:?})",
                    file.display(),
                    support::failing_fields(bytes, false)
                )),
            }
        }
        eprintln!(
            "{}: {} Entities packets, {decoded} decoded, {exact} byte-exact, {unknown} unknown fields",
            file.display(),
            packets.len()
        );
    }
    match errors.first() {
        None => Ok(()),
        Some(first) => Err(format!(
            "{} packets failed to decode; first: {first}",
            errors.len()
        )),
    }
}
