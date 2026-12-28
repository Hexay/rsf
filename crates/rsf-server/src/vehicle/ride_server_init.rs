//! What ServerInit and the embedded children's OnParentSpawning do to the live Rigidbody (`car_body_live`) of a magnet
//! crane and a battering ram: both keep an automatic tensor about an explicit centre of mass.

use rsf_physics::library::Trs;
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

const RAM_HEAD: &str = "ServerOnly/batteringram.head";

/// port: BaseSiegeWeapon.ServerInit's `centerOfMass = centreOfMassTransform.localPosition`; then BaseEntity.OnParentSpawning's
/// SetParent of the embedded head onto the ram (`chain`) at its world pose: its local position rounds anew, and each of its
/// two colliders brings a round (tap CarShapesTap, a spawned ram: one `px setLocalPose`, `px setMass` at nb 71 twice).
/// TODO(exact): a loading save destroys that head and parents the saved one instead.
#[crate::probe::hit]
pub(super) fn ram(body: &mut Body, prefab: &BodyPrefab, chain: &[Trs], com: rsf_physics::Vec3) -> Result<(), String> {
    use rsf_physics::rigid::shape_pose::owner;
    use rsf_unity::unity::transform::{Local, inverse_transform_point, local_for_world, world_position, world_rotation};
    body.unity_set_center_of_mass(com)?;
    let local = |t: &Trs| Local { position: t.position, rotation: t.rotation, scale: t.scale };
    let ram: Vec<Local> = chain.iter().map(local).collect();
    let depth = RAM_HEAD.split('/').count();
    for c in prefab.colliders.iter().filter(|c| c.attached() && super::car_body_live::under(&c.path, RAM_HEAD) && c.levels.len() >= depth) {
        let Some(i) = body.owners.iter().position(|w| owner(w).is_some_and(|o| o.center == c.shape.center() && o.levels == c.levels)) else { continue };
        let mut head = ram.clone();
        head.extend(c.levels[..depth].iter().map(local));
        let (p, q) = (world_position(&head), world_rotation(&head));
        head.truncate(ram.len() + 1);
        let (position, rotation) = (inverse_transform_point(&ram, p), local_for_world(&head, q));
        let mut levels = chain.to_vec();
        levels.push(Trs { position, rotation, scale: c.levels[depth - 1].scale });
        levels.extend_from_slice(&c.levels[depth..]);
        body.shapes[i] = super::car_body_live::shape_words(c, &levels, chain)?;
    }
    (0..2).try_for_each(|_| body.update_mass_distribution_com(body.unity_com))
}
