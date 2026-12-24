use rsf_server::livestock::genes::*;

#[test]
fn a_calfs_genes_give_their_sale_average() {
    // hunt-10 s7 calfmale 33309 ("Sherman", livestock::sync's test).
    assert!((sale_scale(0x041A_D659, &Default::default()) - 1.05).abs() < 1e-6, "vanilla's payload: sale 0.1575 = 1.05 × the wild 0.15");
}
