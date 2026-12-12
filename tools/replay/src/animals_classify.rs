/// `State_AnimalBite.DoDamage` lands ~0.53 s after its `CL_PlayMontage*` (clip fraction + delay).
pub const BITE_MONTAGE_WINDOW: f64 = 1.0;

/// `State_AnimalBite.Damage` (FSM data, not in the truth dump) as vanilla's `HitInfo.Init` probes
/// recorded it on animal targets (botfarm hunt-1, 26139947).
pub fn species_bite(prefab: &str) -> Option<f32> {
    Some(match prefab.rsplit('/').next()? {
        "bear.prefab" => 35.0,
        "wolf2.prefab" => 30.0,
        "panther.prefab" => 60.0,
        "crocodile.prefab" => 40.0,
        _ => return None,
    })
}

/// `DirectionalDamage(Vector3 PointStart, int damageType, int amount)`.
pub fn directional(args: &[u8]) -> Option<([f32; 3], usize, i32)> {
    let mut r = rsf_net::NetReader::new(args);
    let p = [r.f32().ok()?, r.f32().ok()?, r.f32().ok()?];
    Some((p, r.i32().ok()? as usize, r.i32().ok()?))
}

/// An explosion's effect: `Landmine.Explode` / `TimedExplosive.Explode` run it right before their
/// `RadiusDamage`, so a hit in its frame is the blast's (io-devices-s10: a landmine).
pub fn is_explosion(name: &str) -> bool {
    name.rsplit('/').next().is_some_and(|f| f.to_ascii_lowercase().contains("explosion"))
}

/// `TriggerHurtNotChild.OnTick`'s `Effect.server.ImpactEffect`: Flesh on the player at its local
/// `(0, 1, 0)` with no normal.
pub fn is_trigger_impact(name: &str, fx: &rsf_proto::generated::global::EffectData) -> bool {
    (name.contains("fleshbloodimpact") || name.contains("decal_stab_flesh"))
        && (fx.origin.x, fx.origin.y, fx.origin.z) == (0.0, 1.0, 0.0)
        && (fx.normal.x, fx.normal.y, fx.normal.z) == (0.0, 0.0, 0.0)
}
