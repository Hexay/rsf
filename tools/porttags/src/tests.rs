const SRC: &str = r#"use x;

/// port: Foo.Bar
pub fn bar() {
    helper();
}

/// port: Foo.Baz
#[crate::probe::hit]
fn baz() {
    fn inner() {}
}

/// port: Foo.Konst
const fn konst() {}

impl Foo {
    /// port: Foo.Method
    #[inline]
    pub(crate) fn method(&self) {}
}

#[cfg(test)]
mod tests {
    fn t() {}
}
"#;

#[test]
fn port_fns_have_lines_and_sig_lines() {
    let ff = crate::fns::parse(SRC).unwrap_or_default();
    let got: Vec<String> = ff
        .fns
        .iter()
        .map(|f| format!("{} {:?} {:?} {} {} {}", f.ident, f.tag, f.lines, f.sig_line, f.instrumented, f.exempt))
        .collect();
    assert_eq!(
        got,
        [
            "bar Some(\"Foo.Bar\") (3, 6) 4 false false",
            "baz Some(\"Foo.Baz\") (8, 12) 10 true false",
            "inner None (11, 11) 11 false false",
            "konst Some(\"Foo.Konst\") (14, 15) 15 false true",
            "method Some(\"Foo.Method\") (18, 20) 20 false false",
            "t None (25, 25) 25 false false",
        ]
    );
    let hit = |l| ff.enclosing(l, |f| f.hit_tag().is_some()).and_then(crate::fns::FnItem::hit_tag);
    assert_eq!(hit(11), Some("Foo.Baz"), "a nested helper counts as its port fn");
    assert_eq!(hit(5), Some("Foo.Bar"), "linted, every non-const port fn is instrumented");
    assert_eq!(hit(15), None, "const");
    assert!(ff.fns[0].refs.contains("helper"));
    assert!(ff.inert(1) && ff.inert(25) && !ff.inert(21));
}

#[test]
fn device_names_are_traced_literals() {
    let src = "fn a(io: &mut Io) {\n    traced(io, \"Fuel.Use\", Some(id), Vec::new, |io| {\n        traced(io, name, None, Vec::new, |_| ())\n    })\n}\n";
    assert_eq!(crate::io::traced_names(src).into_iter().collect::<Vec<_>>(), ["Fuel.Use"]);
    let all = crate::io::tags("crates/rsf-io/src/device/virt.rs", None, &vec![(1, 1)], false);
    assert!(all.is_err(), "dispatch selects everything");
}

#[test]
fn bot_driver_unreached() {
    fn rs_files(dir: &std::path::Path, out: &mut Vec<std::path::PathBuf>) {
        for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
            let p = e.path();
            if p.is_dir() {
                rs_files(&p, out);
            } else if p.extension().is_some_and(|x| x == "rs") {
                out.push(p);
            }
        }
    }
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut files = Vec::new();
    rs_files(&root.join("crates/rsf-client/src"), &mut files);
    rs_files(&root.join("tools/replay/src"), &mut files);
    for f in files {
        let rel = f.strip_prefix(&root).unwrap_or(&f).to_string_lossy().into_owned();
        if crate::select::UNREACHED.iter().any(|u| rel.starts_with(u)) || rel.ends_with("rsf-client/src/main.rs") {
            continue;
        }
        let src = std::fs::read_to_string(&f).unwrap_or_default();
        let uses = src.lines().any(|l| {
            let code = l.split("//").next().unwrap_or("");
            code.contains("bot::") || code.contains("mod bot") && !rel.ends_with("rsf-client/src/lib.rs")
        });
        assert!(!uses, "{rel} reaches rsf_client::bot: drop it from select::UNREACHED");
    }
}

#[test]
fn hunks_parse_per_side() {
    let d = "diff --git a/x.rs b/x.rs\n--- a/x.rs\n+++ b/x.rs\n@@ -3,0 +4,2 @@ fn\n+a\n+b\n@@ -10 +12,0 @@\n-c\n\
             diff --git a/old.rs b/new.rs\nsimilarity index 100%\n";
    let c = crate::diff::parse(d);
    assert_eq!(c.len(), 2);
    assert_eq!((c[0].old_ranges.clone(), c[0].new_ranges.clone()), (vec![(10, 10)], vec![(4, 5)]));
    assert!(c[1].whole() && c[1].new.as_deref() == Some("new.rs"));
}

#[test]
fn vector_skip_trailers_need_a_reason() {
    let log = "fix x\n\nVector-Skip: Foo.Bar: no scenario reaches it\nVector-Skip: Foo.Baz:\n  Vector-Skip: A+B.C: nav\nVector-Skip: Q.Sum(int, float): unwired\n";
    let got: Vec<String> = crate::vectors::parse_trailers(log).into_iter().collect();
    assert_eq!(got, ["A+B.C", "Foo.Bar", "Q.Sum"]);
}

#[test]
fn vectors_pass_needs_min_and_no_fail_or_skip() -> Result<(), String> {
    let path = std::env::temp_dir().join(format!("porttags-status-{}", std::process::id()));
    let status = r#"{"A.a":{"pass":2,"fail":0,"skip":0},"B.b":{"pass":5,"fail":0,"skip":1},"C.c":{"pass":1,"fail":0,"skip":0},"E.e":{"pass":3,"fail":0,"skip":0,"fail_unmodelled":1}}"#;
    std::fs::write(&path, status).map_err(|e| e.to_string())?;
    let p = path.to_string_lossy().into_owned();
    let pass = |t: &[&str]| crate::vectors::all_pass(&p, &t.iter().map(|s| s.to_string()).collect());
    let got = [pass(&["A.a"])?, pass(&["A.a", "B.b"])?, pass(&["C.c"])?, pass(&["A.a", "D.d"])?, pass(&["E.e"])?];
    _ = std::fs::remove_file(&path);
    assert_eq!(got, [true, false, false, false, false]);
    Ok(())
}

#[test]
fn comment_only_changes_keep_the_code() {
    let base = "//! m\n/// port: A.get_X\npub fn x() -> &'static str { \"// a\" } // t\n";
    let same = crate::comments::same_code;
    assert!(same(base, "//! m2\n/// port: A.X — note\n/// more\npub fn x() -> &'static str { \"// a\" }\n"));
    assert!(same(base, "#![doc = \"m\"]\n#[doc = \"d\"]\npub fn x() -> &'static str {\n    \"// a\"\n}\n"));
    assert!(!same(base, "/// port: A.get_X\npub fn x() -> &'static str { \"// b\" }\n"));
    assert!(!same(base, "/// port: A.get_X\n#[inline]\npub fn x() -> &'static str { \"// a\" }\n"));
    assert!(!same(base, "pub fn x( {"));
}

const COVERED_SRC: &str = r#"use a::b;

/// port: Ai.Lead
pub fn lead(x: u32) -> u32 {
    rsf_vectors::cover::hit("Ai.Lead");
    let f = |y: u32| y + 1;
    f(x)
}

/// port: Ai.Late
fn late(x: u32) -> u32 {
    if x > 1 {
        return 0;
    }
    cover::hit("Ai.Late");
    x
}

fn helper() -> u32 { 1 }

impl Trait for Foo {
    fn go(&self) {}
}

/// port: Ai.Outer
fn outer() {
    cover::hit("Ai.Outer");
    fn nested() {}
}

#[cfg(test)]
mod tests {
    fn t() {}
}
"#;

fn line_of(needle: &str) -> usize {
    COVERED_SRC.lines().position(|l| l.contains(needle)).expect("needle") + 1
}

fn covered(needle: &str) -> Result<std::collections::BTreeSet<String>, String> {
    let l = line_of(needle);
    crate::select::covered_tags(COVERED_SRC, &[(l, l)], false)
}

#[test]
fn covered_tags_take_only_fns_led_by_cover_hit() {
    assert_eq!(covered("let f = |y").unwrap().into_iter().collect::<Vec<_>>(), ["Ai.Lead"], "a closure in a led fn is the fn's");
    assert_eq!(covered("f(x)").unwrap().len(), 1);
    assert!(covered("fn t()").unwrap().is_empty(), "cfg(test) never selects");
}

#[test]
fn covered_tags_unresolvable_changes_select_everything() {
    // a hit after a branch doesn't run on every call
    assert!(covered("return 0").is_err());
    assert!(covered("fn helper").is_err(), "uncovered helper");
    assert!(covered("fn go(&self)").is_err(), "trait impl method");
    assert!(covered("fn nested").is_err(), "nested fn without its own hit");
    assert!(covered("use a::b").is_err(), "a use line can rebind a name");
    assert!(crate::select::covered_tags(COVERED_SRC, &[], true).is_err(), "a whole new file with helpers");
    assert!(crate::select::covered_tags("fn x( {", &[(1, 1)], false).is_err(), "unparsable");
}
