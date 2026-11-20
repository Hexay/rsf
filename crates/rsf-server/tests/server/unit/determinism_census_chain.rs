#[test]
fn brain_row_at_an_unlogged_pose_takes_its_schedules_owner() {
    let log = "1 InvokeHandler 0 0 X.Y T 9 -1 0 a.prefab@0\n\
        10 InvokeHandler 3 0.3125 BaseEntity.NetworkPositionTick TunnelDweller 5 0.095 0.005 td.prefab@1\n\
        10 InvokeHandler 4 0.3125 BaseAIBrain.TickMovement ScientistBrain 0 0.1 0.01 td.prefab@1\n\
        10 InvokeHandler 5 0.31 BaseAIBrain.TickMovement ScientistBrain 0 0.1 0.01 sc.prefab@2\n\
        10 InvokeHandler 6 0.31 BaseEntity.NetworkPositionTick ScarecrowNPC 6 0.095 0.005 sc.prefab@2\n\
        14 InvokeHandler 4 0.4175 BaseAIBrain.TickMovement ScientistBrain 0 0.1 0.01 td.prefab@3";
    let ids: Vec<u64> = rsf_server::determinism::census::log_lines(log).into_iter().map(|l| l.1).collect();
    assert_eq!(ids, [9, 5, 5, 6, 6, 5]);
}
