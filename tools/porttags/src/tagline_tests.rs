use crate::tagline::{fix_src, inlines_line, multi};

#[test]
fn inlines_lines_list_their_callees() {
    assert_eq!(inlines_line("    /// inlines: BasePlayer.FindSleeping, A.B."), Some(vec!["BasePlayer.FindSleeping".into(), "A.B".into()]));
    assert_eq!(inlines_line("/// port: A.B"), None);
}

#[test]
fn multi_reads_separators_and_qualifies_bare_names() {
    let m = |l: &str| multi(l).map(|v| v.join(" | "));
    assert_eq!(m("/// port: BearTrap.Arm / Landmine.Arm"), Some("BearTrap.Arm | Landmine.Arm".into()));
    assert_eq!(m("  /// port: Mathf.Min / Max (float): `a < b`"), Some("Mathf.Min | Mathf.Max".into()));
    assert_eq!(m("/// port: W.Mount(Item,int) + SetSlot/WS.SetItem."), Some("W.Mount(Item,int) | W.SetSlot | WS.SetItem".into()));
    assert_eq!(m("/// port: A.B, C.D and E.F"), Some("A.B | C.D | E.F".into()));
    assert_eq!(m("/// port: Outer+Inner.M"), None);
    assert_eq!(m("/// port: A.Die + OnDied's `Kill(Gib)`"), None);
    assert_eq!(m("/// port: A.B, then Lerp(src, dst)"), None);
    assert_eq!(m("/// port: A.B — see C.D / E.F"), None);
    assert_eq!(m("/// port: A.B / C.D's lock part"), None);
    assert_eq!(m("/// port: A.B / C.D(x)'s"), None);
    assert_eq!(m("/// port: A.B / C.D."), Some("A.B | C.D".into()));
    assert_eq!(m("/// port: CreateEntity + Spawn of a type"), None);
}

#[test]
fn fix_keeps_the_note_on_the_first_line_and_appends_below_it() {
    let src = "/// port: A.B / C.D — note that\n/// goes on\n///\n/// port: X.Y\nfn f() {}\n";
    let (out, n) = fix_src(src);
    assert_eq!(n, 1);
    assert_eq!(out, "/// port: A.B — note that\n/// goes on\n/// port: C.D\n///\n/// port: X.Y\nfn f() {}\n");
    let (same, n) = fix_src("/// port: A.B\nfn g() {}\n");
    assert_eq!((same.as_str(), n), ("/// port: A.B\nfn g() {}\n", 0));
}
