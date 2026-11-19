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
    let log = "fix x\n\nVector-Skip: Foo.Bar: no scenario reaches it\nVector-Skip: Foo.Baz:\n  Vector-Skip: A+B.C: nav\n";
    let got: Vec<String> = crate::vectors::parse_trailers(log).into_iter().collect();
    assert_eq!(got, ["A+B.C", "Foo.Bar"]);
}

#[test]
fn vectors_pass_needs_min_and_no_fail_or_skip() -> Result<(), String> {
    let path = std::env::temp_dir().join(format!("porttags-status-{}", std::process::id()));
    let status = r#"{"A.a":{"pass":2,"fail":0,"skip":0},"B.b":{"pass":5,"fail":0,"skip":1},"C.c":{"pass":1,"fail":0,"skip":0}}"#;
    std::fs::write(&path, status).map_err(|e| e.to_string())?;
    let p = path.to_string_lossy().into_owned();
    let pass = |t: &[&str]| crate::vectors::all_pass(&p, &t.iter().map(|s| s.to_string()).collect());
    let got = [pass(&["A.a"])?, pass(&["A.a", "B.b"])?, pass(&["C.c"])?, pass(&["A.a", "D.d"])?];
    _ = std::fs::remove_file(&path);
    assert_eq!(got, [true, false, false, false]);
    Ok(())
}
