//! `porttags lint`'s ledger stage: every `/// port:` tag under crates/ resolves to one vanilla
//! method (`task port:ledger`; rules: tools/rsre/README.md § Port ledger). Lists each unresolved
//! tag and fails on those whose line is new since merge-base(base, HEAD), so the count only drops.
//! Skipped with a note when rsre can't run (no task/dotnet, no build index).

use std::collections::{BTreeMap, BTreeSet};
use std::process::Command;

use serde_json::Value;

use crate::diff;

#[derive(Debug, PartialEq)]
pub struct Unresolved {
    /// `file:line`, repo-relative.
    pub at: String,
    pub tag: String,
    pub error: String,
}

/// Prints every unresolved tag; returns how many are on lines new since the merge base (`None` = not checked).
pub fn check(base: &str) -> Result<Option<usize>, String> {
    let Some(list) = run()? else { return Ok(None) };
    let Ok(mb) = diff::git(&["merge-base", base, "HEAD"]) else {
        println!("porttags lint: no merge-base with {base}, unresolved port tags not checked");
        return Ok(None);
    };
    let mb = mb.trim();
    let mut old: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    let mut fresh = 0;
    for u in &list {
        let Some((file, line)) = u.at.rsplit_once(':') else { continue };
        let text = std::fs::read_to_string(file)
            .ok()
            .and_then(|s| Some(s.lines().nth(line.parse::<usize>().ok()?.checked_sub(1)?)?.trim().to_owned()))
            .unwrap_or_default();
        let before = old
            .entry(file.to_owned())
            .or_insert_with(|| diff::content(Some(mb), file).unwrap_or_default().lines().map(|l| l.trim().to_owned()).collect());
        let new = !before.contains(&text);
        fresh += usize::from(new);
        println!("{}{}  {}  -- {}", if new { "NEW " } else { "" }, u.at, u.tag, u.error);
    }
    println!(
        "porttags lint: {} port tags don't resolve, {fresh} on new lines (fail): name one method, `Type.Method[(Params)]` (tools/rsre/README.md § Port ledger)",
        list.len()
    );
    Ok(Some(fresh))
}

fn run() -> Result<Option<Vec<Unresolved>>, String> {
    let path = std::env::temp_dir().join(format!("porttags-ledger-{}.json", std::process::id()));
    let out = match Command::new("task").args(["port:ledger", "--", "--report"]).arg(&path).output() {
        Ok(o) => o,
        Err(e) => {
            println!("porttags lint: unresolved port tags not checked (task: {e})");
            return Ok(None);
        }
    };
    let text = std::fs::read_to_string(&path);
    _ = std::fs::remove_file(&path);
    let Ok(text) = text else {
        let err = String::from_utf8_lossy(&out.stderr);
        let last = err.lines().rev().find(|l| !l.trim().is_empty()).unwrap_or("");
        println!("porttags lint: unresolved port tags not checked (task port:ledger exit {:?}: {last})", out.status.code());
        return Ok(None);
    };
    parse(&text).map(Some)
}

/// The tags of an rsre ledger report that carry an `Error`.
pub fn parse(text: &str) -> Result<Vec<Unresolved>, String> {
    let v: Value = serde_json::from_str(text).map_err(|e| format!("ledger report: {e}"))?;
    let s = |t: &Value, k: &str| t[k].as_str().unwrap_or("").to_owned();
    Ok(v["Tags"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|t| t["Error"].is_string())
        .map(|t| {
            let hint = t["Hint"].as_str().map(|h| format!("({h})")).unwrap_or_default();
            Unresolved { at: s(t, "Where"), tag: s(t, "Tag") + &hint, error: s(t, "Error") }
        })
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unresolved_of_a_report() -> Result<(), String> {
        let r = r#"{"Build":"1","Tags":[
            {"Where":"a.rs:3","Tag":"A.B","Hint":null,"Kind":"method","Keys":["A::B()"],"Error":null},
            {"Where":"b.rs:9","Tag":"A.C","Hint":"int,x","Kind":"-","Keys":[],"Error":"no overload matches the hint"},
            {"Where":"c.rs:1","Tag":"ServerMgr","Hint":null,"Kind":"-","Keys":[],"Error":"names a type, not a method"}]}"#;
        let got = parse(r)?;
        assert_eq!(got.len(), 2);
        assert_eq!(got[0], Unresolved { at: "b.rs:9".into(), tag: "A.C(int,x)".into(), error: "no overload matches the hint".into() });
        assert_eq!(got[1].tag, "ServerMgr");
        Ok(())
    }
}
