use crate::shared::scan;
use crate::sources::parse_batch;

fn suspects(src: &str) -> Vec<(String, Vec<String>)> {
    scan(src).unwrap_or_default().into_iter().map(|s| (s.ident, s.suspect)).collect()
}

#[test]
fn attribute_records_only_the_first_of_several_tags() {
    let src = "/// port: A.Go\n/// port: B.Go\n#[crate::probe::hit]\nfn go() {}\n";
    let s = scan(src).unwrap_or_default();
    assert_eq!(s[0].tags, ["A.Go", "B.Go"]);
    assert_eq!(s[0].recorded, ["A.Go"]);
    assert_eq!(s[0].suspect, ["A.Go"]);
}

#[test]
fn kind_dispatch_after_the_hit_is_suspect() {
    let src = r#"
/// port: A.Run
#[hit(tag = "A.Run")]
fn run(n: &N) { match n.kind { Kind::A => a(), Kind::B => b(), _ => {} } }
fn early(io: &mut Io) { crate::trace::mark("C.Init"); match &io.n(1).class { Class::C => c(), Class::D => d() } }
"#;
    assert_eq!(suspects(src), [("run".into(), vec!["A.Run".into()]), ("early".into(), vec!["C.Init".into()])]);
}

#[test]
fn hits_inside_the_arms_and_extractions_are_honest() {
    let src = r#"
fn per_arm(io: &mut Io) { match io.n(1).kind { Kind::A => traced(io, "A.X", None, Vec::new, |_| ()), Kind::B => mark("B.X") } }
/// port: A.Y
#[hit]
fn extract(io: &mut Io) { let s = match &mut io.m(1).kind { Kind::A(s) => s, _ => return }; }
/// port: A.Z
#[hit]
fn options(kind: Option<u8>) { match kind { Some(1) => (), None => (), _ => () } }
#[cfg(test)]
mod tests {
    /// port: T.A
    /// port: T.B
    #[hit]
    fn t() {}
}
"#;
    assert!(scan(src).unwrap_or_default().is_empty());
}

#[test]
fn several_tags_without_a_hit_are_listed_unrecorded() {
    let s = scan("/// port: A.B / C\nfn f() {}\n").unwrap_or_default();
    assert_eq!((s[0].tags.clone(), s[0].recorded.is_empty(), s[0].suspect.is_empty()), (vec!["A.B".into(), "A.C".into()], true, true));
}

#[test]
fn dupe_sites_are_one_per_method_and_fn() {
    let src = "/// port: A.B(Int32)\n/// port: A.B(Single)\nfn b() {}\n/// port: A.B\nfn b2() { b() }\n/// port: A.C\nconst X: u8 = 1;\n";
    let ff = crate::fns::parse(src).unwrap_or_default();
    let sites: Vec<(String, usize, Option<String>)> =
        crate::dupes::tag_sites(src, &ff).into_iter().map(|(t, l, k)| (t, l, k.map(|k| ff.fns[k].ident.clone()))).collect();
    let want = [("A.B", 1, Some("b")), ("A.B", 4, Some("b2")), ("A.C", 6, None)].map(|(t, l, f)| (t.to_owned(), l, f.map(str::to_owned)));
    assert_eq!(sites, want);
}

#[test]
fn cat_file_batch_output_parses() {
    let out = b"abc blob 3\nfoo\nx:y missing\ndef blob 0\n\n";
    assert_eq!(parse_batch(out, 3), Ok(vec![Some("foo".into()), None, Some(String::new())]));
}
