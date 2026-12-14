//! One case per edit kind that once gave, or could give, a wrong pass.

use super::find;

fn refused(old: &str, new: &str) -> Vec<String> {
    let items = |s| syn::parse_file(s).unwrap().items;
    find(&items(old), &items(new))
}

#[track_caller]
fn refuses(old: &str, new: &str, why: &str) {
    let r = refused(old, new);
    assert!(r.iter().any(|r| r.contains(why)), "{old} -> {new}: {r:?}");
}

#[track_caller]
fn takes(old: &str, new: &str) {
    assert_eq!(refused(old, new), Vec::<String>::new(), "{old} -> {new}");
}

#[test]
fn signatures() {
    for new in ["fn f(y: i32) -> i32 { y }", "fn f(mut x: i32) -> i32 { x += 1; x }", "fn f(x: i32) -> i64 { 0 }", "fn f(x: i32) -> i32 where (): Sized { x }"] {
        refuses("fn f(x: i32) -> i32 { x }", new, "signature");
        refuses("impl S { fn f(x: i32) -> i32 { x } }", &format!("impl S {{ {new} }}"), "signature");
        refuses("mod m { fn f(x: i32) -> i32 { x } }", &format!("mod m {{ {new} }}"), "signature");
    }
}

#[test]
fn attributes() {
    let hit = "/// port: A.B\n#[crate::probe::hit]\nfn f() {}";
    refuses(hit, "/// port: A.B\nfn f() {}", "attributes of fn f");
    refuses(hit, "/// port: A.C\n#[crate::probe::hit]\nfn f() {}", "attributes of fn f");
    refuses(hit, "/// port: A.B\n#[crate::probe::hit(ent = e)]\nfn f() {}", "attributes of fn f");
    refuses("fn f() {}", "#[track_caller]\nfn f() {}", "attributes of fn f");
    refuses("mod m;", "#[path = \"n.rs\"]\nmod m;", "attributes of mod m");
    takes("/// port: A.B\nfn f() {}", hit);
    takes("/// port: A.B, once\nfn f() {}", "/// port: A.C\nfn f() {}");
    takes(hit, "/// port: A.B — as it stands\n/// more\n#[crate::probe::hit]\n#[inline]\nfn f() { g() }");
}

#[test]
fn impl_blocks() {
    let body = "impl S { /// port: A.B\n#[hit]\nfn f(&self) {} }";
    refuses(body, &format!("#[crate::probe::methods]\n{body}"), "impl around f");
    refuses(&format!("#[crate::probe::methods]\n{body}"), body, "impl around f");
    refuses("impl T for S<'_> { fn f() {} }", "impl T for S<'_> where S<'static>: U { fn f() {} }", "impl around f");
    refuses(body, "impl S { /// port: A.B\nfn f(&self) {} }", "attributes of fn f");
    refuses(body, "impl S {}", "port method f is gone");
    takes(&format!("#[methods]\n{body}"), "#[methods]\nimpl S { /// port: A.B\n#[hit]\nfn f(&self) { g() } fn h(&self) {} }");
}

#[test]
fn const_fns() {
    refuses("const fn f() -> i32 { 1 } const X: i32 = f();", "const fn f() -> i32 { 2 } const X: i32 = f();", "const fn f");
    refuses("impl S { const fn f() -> i32 { 1 } }", "impl S { const fn f() -> i32 { 2 } }", "const fn f");
    takes("const fn f() -> i32 { 1 } fn g() {}", "const fn f() -> i32 { 1 } fn g() { f(); }");
}

#[test]
fn imports() {
    refuses("use a::Foo; struct S { f: Foo }", "use b::Foo; struct S { f: Foo }", "struct S names an import");
    refuses("use a::Tr; fn f(x: i32) { x.m() }", "use b::Us; fn f(x: i32) { x.m() }", "trait import");
    refuses("use a::*; fn f() { g() }", "use b::*; fn f() { g() }", "glob");
    takes("use a::Foo; fn f() { Foo::new() }", "use a::Foo; use b::Tr; fn f() { Foo::new().m() }");
}

/// The whole overlay of one changed file of a toy crate whose `#[hit]` expands to `crate::probe::open` and `MARK`.
fn overlay(name: &str, file: &str, old: &str, new: &str) -> bool {
    let d = std::env::temp_dir().join(format!("fastloop-{name}-{}", std::process::id()));
    let write = |p: &str, t: &str| {
        let p = d.join(p);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, t).unwrap();
    };
    write("crates/rsf-port/src/lib.rs", "// closed\nfn hit() { quote! { crate::probe::open(MARK) } }");
    write("map", "probe.rs\tprobe\nuser.rs\tuser\n");
    for (side, text) in [("old/rsf-server/src", old), ("crates/rsf-server/src", new)] {
        write(&format!("{side}/probe.rs"), "");
        write(&format!("{side}/user.rs"), "fn f() { crate::probe::open(1) }");
        write(&format!("{side}/{file}"), text);
    }
    let r = super::super::run(&d.join("map"), &d.join("old/rsf-server/src"), &d.join("crates/rsf-server/src"), &d.join("ov.rs"), &[file]).unwrap();
    std::fs::remove_dir_all(&d).unwrap();
    r
}

#[test]
fn what_hit_expands_to() {
    assert!(!overlay("generic", "probe.rs", "pub fn open<T>(t: T) { a(t) }", "pub fn open<T>(t: T) { b(t) }"));
    assert!(!overlay("inline", "probe.rs", "#[inline]\npub fn open(t: u8) { a(t) }", "#[inline]\npub fn open(t: u8) { b(t) }"));
    assert!(!overlay("const", "probe.rs", "pub const MARK: u8 = 1;", "pub const MARK: u8 = 2;"));
    // one body, reached by the jump; a generic fn no port names
    assert!(overlay("plain", "probe.rs", "pub fn open(t: u8) { a(t) }", "pub fn open(t: u8) { b(t) }"));
    assert!(overlay("closed", "probe.rs", "pub fn closed<T>(t: T) { a(t) }", "pub fn closed<T>(t: T) { b(t) }"));
}

#[test]
fn cfg_test_code_is_not_compiled_in() {
    takes("#[cfg(test)] mod tests { fn f(x: i32) {} }", "#[cfg(test)] mod tests { fn f(y: i64) {} }");
}
