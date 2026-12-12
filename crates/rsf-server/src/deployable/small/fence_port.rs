//! `GraveyardFence` / `IceFence` (GraveyardFence.cs, IceFence.cs): pillar colliders that hide where
//! a neighbouring fence's pillar overlaps, and the ice fence's net-id-seeded style. Breadth pass:
//! unwired; the overlap queries are values.

/// One pillar's `Physics.OverlapBox` (mask 2097152) hits: per collider, (tagged "Usable
/// Auxiliary", its entity's net id if any, is the pillar itself).
pub type PillarHits = Vec<(bool, Option<u64>, bool)>;

/// port: GraveyardFence.UpdatePillars
/// port: IceFence.UpdatePillars
/// — each pillar's active state: off when another fence's auxiliary collider overlaps it.
#[crate::probe::hit]
pub fn update_pillars(net_id: u64, pillars: &[PillarHits]) -> Vec<bool> {
    pillars
        .iter()
        .map(|hits| !hits.iter().any(|&(aux, ent, own)| aux && ent.is_some_and(|e| e != net_id) && !own))
        .collect()
}

/// port: GraveyardFence.ServerInit — after `SimpleBuildingBlock.ServerInit`.
#[crate::probe::hit]
pub fn server_init(net_id: u64, pillars: &[PillarHits]) -> Vec<bool> {
    update_pillars(net_id, pillars)
}

/// port: GraveyardFence.DestroyShared — after the base's: the fences within 5 m (mask 2097152)
/// re-run `UpdatePillars` (returned as their ids).
#[crate::probe::hit]
pub fn destroy_shared(nearby_fences: &[u64]) -> Vec<u64> {
    nearby_fences.to_vec()
}

/// port: IceFence.GetStyleFromID — `SeedRandom.Range(net id, 0, styles.Length)`.
#[crate::probe::hit]
pub fn get_style_from_id(net_id: u64, styles: i32) -> i32 {
    crate::gather::tree::seed_range(net_id as u32, 0, styles)
}

/// port: IceFence.SetStyle — the style objects' active flags (only `style` on).
#[crate::probe::hit]
pub fn set_style(style: i32, styles: usize) -> Vec<bool> {
    (0..styles).map(|i| i as i32 == style).collect()
}

/// port: IceFence.InitStyle — `init` is never set, so always restyles.
#[crate::probe::hit]
pub fn init_style(init: bool, net_id: u64, styles: usize) -> Option<Vec<bool>> {
    (!init).then(|| set_style(get_style_from_id(net_id, styles as i32), styles))
}

/// port: IceFence.ServerInit — the fence's own init, then style and pillars.
#[crate::probe::hit]
pub fn ice_server_init(net_id: u64, styles: usize, pillars: &[PillarHits]) -> (Option<Vec<bool>>, Vec<bool>, Vec<bool>) {
    let first = server_init(net_id, pillars);
    (init_style(false, net_id, styles), first, update_pillars(net_id, pillars))
}
