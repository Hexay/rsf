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
fn hunks_parse_per_side() {
    let d = "diff --git a/x.rs b/x.rs\n--- a/x.rs\n+++ b/x.rs\n@@ -3,0 +4,2 @@ fn\n+a\n+b\n@@ -10 +12,0 @@\n-c\n\
             diff --git a/old.rs b/new.rs\nsimilarity index 100%\n";
    let c = crate::diff::parse(d);
    assert_eq!(c.len(), 2);
    assert_eq!((c[0].old_ranges.clone(), c[0].new_ranges.clone()), (vec![(10, 10)], vec![(4, 5)]));
    assert!(c[1].whole() && c[1].new.as_deref() == Some("new.rs"));
}
