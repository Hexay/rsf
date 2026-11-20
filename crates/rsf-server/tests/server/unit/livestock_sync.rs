use rsf_server::livestock::sync::*;

fn hex(s: &str) -> Vec<u8> {
    (0..s.len()).step_by(2).map(|i| u8::from_str_radix(&s[i..i + 2], 16).unwrap()).collect()
}

#[test]
fn a_calfs_sync_vars_give_its_genes() {
    // hunt-10 s7 calfmale 33309's syncVars ("Sherman").
    let b = hex("01000000000000000007000000536865726d616e0000000000000000000000000000000059d61a0400000000");
    let v = sync_vars(&b).unwrap();
    assert_eq!(v, SyncVars { is_male: true, leading: 0, home_tc: 0, genes: 0x041A_D659 });
    assert_eq!(ranges(&b).unwrap()[LEADING_PLAYER as usize], 20..28);
}
