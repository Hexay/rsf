// truth spawngroups.json of a 1000/12345 boot (out/truth-stage/npc54-sg): baseseed 2623026,
// spawnedCells at origin (-328, -328) + 12 m steps
#[test]
fn a_vanilla_layout_from_its_seed() {
    let want = [(0, 1), (1, 0), (1, 1), (1, 2), (2, 1), (2, 2), (2, 3), (3, 0), (3, 1), (3, 2), (3, 3), (3, 4), (4, 3)];
    let got = rsf_server::spawn_group::dungeon_grid::generate(2_623_026, 6);
    assert_eq!(got.iter().map(|c| (c.0, c.1)).collect::<Vec<_>>(), want);
    assert_eq!(got.iter().filter(|c| c.2).map(|c| (c.0, c.1)).collect::<Vec<_>>(), [(3, 0)]);
}
