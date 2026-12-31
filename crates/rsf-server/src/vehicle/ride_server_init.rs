//! What ServerInit and the embedded child's OnParentSpawning do to the live Rigidbody (`car_body_live`) of a magnet
//! crane: an automatic tensor about an explicit centre of mass.

use rsf_physics::rigid::body::Body;

use super::conditionals::body_data::BodyPrefab;

/// The crane prefab's `MagnetCrane.OnTriggers`.
const CRANE_ON_TRIGGERS: [&str; 3] = ["Server/PlayerHurtRearTrigger", "Server/PlayerRepelTrigger", "Server/PlayerHurtFrontTrigger"];
const CRANE_FUEL_STORAGE: &str = "Server/fuel_storage";

/// port: MagnetCrane.ServerInit's `centerOfMass = COM.localPosition` and `OnTriggers[i].SetActive(false)`, a detach and a
/// mass round each; then BaseEntity.OnParentSpawning's SetParent of the embedded fuel storage, a round for its collider.
/// TODO(exact): a loading save destroys that child and parents the saved one instead; an engine start brings the triggers back.
#[crate::probe::hit]
pub(super) fn crane(body: &mut Body, prefab: &BodyPrefab, com: rsf_physics::Vec3) -> Result<(), String> {
    use rsf_physics::rigid::shape_pose::owner;
    body.unity_set_center_of_mass(com)?;
    let at = |body: &Body, path: &str| {
        let c = prefab.colliders.iter().find(|c| c.path == path)?;
        body.owners.iter().position(|w| owner(w).is_some_and(|o| o.center == c.shape.center() && o.levels == c.levels))
    };
    for path in CRANE_ON_TRIGGERS {
        if let Some(i) = at(body, path) {
            body.shapes.swap_remove(i);
            body.owners.swap_remove(i);
            body.update_mass_distribution_com(body.unity_com)?;
        }
    }
    match at(body, CRANE_FUEL_STORAGE) {
        Some(_) => body.update_mass_distribution_com(body.unity_com),
        None => Ok(()),
    }
}

