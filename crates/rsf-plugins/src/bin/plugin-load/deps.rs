//! A plugin's dependency files, found by name in the plugin's own directory, else in
//! `RSF_PLUGIN_DEPS` (`:`-separated dirs, e.g. a wider corpus).

use std::path::{Path, PathBuf};

/// Oxide's `// Requires: Name` dependencies, transitively.
pub fn requires(file: &Path) -> Vec<PathBuf> {
    closure(file, false)
}

/// `requires` plus the plugin's own soft `[PluginReference]` partners (and their `requires`):
/// the one-plugin load check judges it as on a server that has them. Partners' partners are
/// not staged (they pull in dozens of unrelated plugins).
pub fn with_refs(file: &Path) -> Vec<PathBuf> {
    closure(file, true)
}

fn closure(file: &Path, soft: bool) -> Vec<PathBuf> {
    let mut dirs = vec![file.parent().unwrap_or(Path::new(".")).to_path_buf()];
    dirs.extend(std::env::var_os("RSF_PLUGIN_DEPS").iter().flat_map(std::env::split_paths));
    let mut found: Vec<PathBuf> = Vec::new();
    let mut queue = vec![file.to_path_buf()];
    while let Some(f) = queue.pop() {
        let text = std::fs::read_to_string(&f).unwrap_or_default();
        let mut names = required_names(&text);
        if soft && f == file {
            names.extend(reference_names(&text));
        }
        for name in names {
            let Some(p) = dirs.iter().map(|d| d.join(format!("{name}.cs"))).find(|p| p.is_file()) else { continue };
            if p != file && !found.contains(&p) {
                found.push(p.clone());
                queue.push(p);
            }
        }
    }
    found
}

fn required_names(text: &str) -> Vec<String> {
    text.lines()
        // Many plugins start with a UTF-8 BOM, which trim() keeps.
        .filter_map(|l| l.trim_start_matches('\u{feff}').trim().strip_prefix("//")?.trim().strip_prefix("Requires:"))
        .map(|n| n.trim().trim_end_matches(".cs").to_owned())
        .filter(|n| !n.is_empty())
        .collect()
}

/// `[PluginReference] Plugin A, B;` → A, B; `[PluginReference("X")] Plugin a;` → X. Comments
/// between the attribute and the declaration are skipped.
fn reference_names(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    for (at, _) in text.match_indices("[PluginReference") {
        let rest = &text[at + "[PluginReference".len()..];
        let Some(close) = rest.find(']') else { continue };
        let named = rest[..close].split('"').nth(1).filter(|n| !n.is_empty());
        let decl: String = rest[close + 1..]
            .lines()
            .map(|l| l.split("//").next().unwrap_or_default())
            .collect::<Vec<_>>()
            .join(" ");
        let Some(decl) = decl.split(';').next() else { continue };
        if let Some(n) = named {
            out.push(n.to_owned());
            continue;
        }
        for part in decl.split(',') {
            let field = part.split('=').next().unwrap_or_default().split_whitespace().last().unwrap_or_default();
            if !field.is_empty() && field.chars().all(|c| c.is_alphanumeric() || c == '_') {
                out.push(field.to_owned());
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::reference_names;

    #[test]
    fn plugin_reference_forms() {
        let src = "[PluginReference] private readonly Plugin Friends, Clans;\n\
                   [PluginReference]\n// ReSharper disable once X\nPlugin ZoneManager = null;\n\
                   [PluginReference(\"PlaceholderAPI\")]\nprivate Plugin _placeholders = null;";
        assert_eq!(reference_names(src), ["Friends", "Clans", "ZoneManager", "PlaceholderAPI"]);
    }
}
