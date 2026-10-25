//! Finds the Rust client (Steam app 252490) through Steam's library list.

use std::path::{Path, PathBuf};

const CLIENT_APP: &str = "252490";
const STEAM_ROOTS: &[&str] = &[r"C:\Program Files (x86)\Steam", r"C:\Program Files\Steam"];

/// Every `"key"  "value"` pair with this key in a VDF/ACF file, unescaped.
fn values(text: &str, key: &str) -> Vec<String> {
    let quoted = format!("\"{key}\"");
    text.lines()
        .filter_map(|l| l.trim().strip_prefix(&quoted))
        .filter_map(|rest| {
            let rest = rest.trim();
            Some(
                rest.strip_prefix('"')?
                    .strip_suffix('"')?
                    .replace(r"\\", r"\"),
            )
        })
        .collect()
}

fn libraries(root: &Path) -> Vec<PathBuf> {
    let vdf = root.join("steamapps").join("libraryfolders.vdf");
    let mut out: Vec<PathBuf> = std::fs::read_to_string(vdf)
        .map(|t| values(&t, "path").into_iter().map(PathBuf::from).collect())
        .unwrap_or_default();
    out.push(root.to_path_buf());
    out
}

/// The first library holding the client, with its app manifest's text.
fn client_manifest() -> Option<(PathBuf, String)> {
    STEAM_ROOTS
        .iter()
        .flat_map(|r| libraries(Path::new(r)))
        .find_map(|lib| {
            let acf = lib
                .join("steamapps")
                .join(format!("appmanifest_{CLIENT_APP}.acf"));
            Some((lib, std::fs::read_to_string(acf).ok()?))
        })
}

/// `<library>/steamapps/common/<installdir>/Bundles` of the first library holding the client.
pub fn client_bundles() -> Option<PathBuf> {
    let (lib, text) = client_manifest()?;
    let dir = values(&text, "installdir").into_iter().next()?;
    let bundles = lib
        .join("steamapps")
        .join("common")
        .join(dir)
        .join("Bundles");
    bundles.is_dir().then_some(bundles)
}

/// The installed client's Steam build id.
pub fn client_build() -> Option<String> {
    values(&client_manifest()?.1, "buildid").into_iter().next()
}

/// Every `*.bundle` under `dir`, sorted.
pub fn bundles_under(dir: &Path) -> std::io::Result<Vec<PathBuf>> {
    let mut out = Vec::new();
    let mut stack = vec![dir.to_path_buf()];
    while let Some(d) = stack.pop() {
        for entry in std::fs::read_dir(&d)? {
            let path = entry?.path();
            if path.is_dir() {
                stack.push(path);
            } else if path.extension().is_some_and(|e| e == "bundle") {
                out.push(path);
            }
        }
    }
    out.sort();
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::values;

    #[test]
    fn reads_quoted_values_unescaped() {
        let vdf = "\"0\"\n{\n\t\"path\"\t\t\"D:\\\\SteamLibrary\"\n\t\"label\"\t\"\"\n}\n";
        assert_eq!(values(vdf, "path"), vec![r"D:\SteamLibrary".to_string()]);
        assert!(values(vdf, "installdir").is_empty());
    }
}
