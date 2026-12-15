use rsf_server::vector::spelling::Spellings;

#[test]
fn namespace_nesting_and_accessors_resolve() {
    let s = Spellings::new(["EngineStorage.OnModuleDamaged", "BaseAIBrain+BasicAIState.StateEnter", "BasePlayer.IsBeingSpectated", "BaseNetworkable.limitNetworking"]);
    let setter = |t: &str| t == "BaseNetworkable.limitNetworking";
    assert_eq!(s.resolve("Rust.Modular.EngineStorage.OnModuleDamaged", setter), Some("EngineStorage.OnModuleDamaged"));
    assert_eq!(s.resolve("BaseAIBrain.BasicAIState.StateEnter", setter), Some("BaseAIBrain+BasicAIState.StateEnter"));
    assert_eq!(s.resolve("BasePlayer.get_IsBeingSpectated", setter), Some("BasePlayer.IsBeingSpectated"));
    assert_eq!(s.resolve("BasePlayer.set_IsBeingSpectated", setter), None);
    assert_eq!(s.resolve("BaseNetworkable.set_limitNetworking", setter), Some("BaseNetworkable.limitNetworking"));
    assert_eq!(s.resolve("BaseNetworkable.get_limitNetworking", setter), None);
    assert_eq!(s.resolve("OnModuleDamaged", setter), None);
}
