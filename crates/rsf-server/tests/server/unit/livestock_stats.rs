#[test]
fn a_cows_chain_resolves_the_namespaced_declaration() {
    let d = crate::rpc_surface::resolve(rsf_server::livestock::stats::REQUEST_ANIMAL_STATS, &["Cow", "LivestockAnimal"]).expect("surface.json entry");
    assert_eq!(d.method, "RequestAnimalStats");
    assert_eq!(d.guards.len(), 2, "CallsPerSecond(2), IsVisible(3)");
}
