//! Embedded child entities of a battering ram and a siege tower on the live Rigidbody (`car_body_live`):
//! BaseEntity.OnParentSpawning's SetParent at their world pose.

use rsf_physics::library::Trs;
use rsf_physics::rigid::body::Body;

use super::conditionals::body_data::{BodyCollider, BodyPrefab};

const RAM_HEAD: &str = "ServerOnly/batteringram.head";
const TOWER_BRIDGES: [&str; 3] = ["ServerOnly/siegetower.DrawBridge_01", "ServerOnly/siegetower.DrawBridge_02", "ServerOnly/siegetower.DrawBridge_03"];

/// port: BaseSiegeWeapon.ServerInit's `centerOfMass = centreOfMassTransform.localPosition`; then BaseEntity.OnParentSpawning's
/// SetParent of the embedded head onto the ram (`chain`).
/// TODO(exact): a loading save destroys that head and parents the saved one instead.
#[crate::probe::hit]
pub(super) fn ram(body: &mut Body, prefab: &BodyPrefab, chain: &[Trs], com: rsf_physics::Vec3) -> Result<(), String> {
    body.unity_set_center_of_mass(com)?;
    reparent(body, prefab, chain, RAM_HEAD)
}

/// [`ram`] for a siege tower's three embedded drawbridges.
/// TODO(exact): vanilla's `Bone_cog` capsule stands 5.4 mm off its prefab pose (docs/server/VEHICLES-SIEGE.md § Siege engines);
/// z is 2e-6 off vanilla's after the SetParent; a loading save destroys the embedded ones and parents the saved ones instead.
pub(super) fn tower(body: &mut Body, prefab: &BodyPrefab, chain: &[Trs], com: rsf_physics::Vec3) -> Result<(), String> {
    body.unity_set_center_of_mass(com)?;
    TOWER_BRIDGES.iter().try_for_each(|root| reparent(body, prefab, chain, root))
}

/// SetParent(worldPositionStays) of the child at `root`: its local position rounds anew, and each of its colliders brings a
/// mass round (tap CarShapesTap, a spawned ram: one `px setLocalPose`, `px setMass` at nb 71 twice).
fn reparent(body: &mut Body, prefab: &BodyPrefab, chain: &[Trs], root: &str) -> Result<(), String> {
    use rsf_physics::rigid::shape_pose::owner;
    use rsf_unity::unity::transform::{Local, inverse_transform_point, local_for_world, world_position, world_rotation};
    let local = |t: &Trs| Local { position: t.position, rotation: t.rotation, scale: t.scale };
    let parent: Vec<Local> = chain.iter().map(local).collect();
    let depth = root.split('/').count();
    let mine = |c: &&BodyCollider| c.attached() && super::car_body_live::under(&c.path, root) && c.levels.len() >= depth;
    for c in prefab.colliders.iter().filter(mine) {
        let same = |w: &Vec<u32>| owner(w).is_some_and(|o| o.kind == c.shape.kind() && o.center == c.shape.center() && o.levels == c.levels);
        let Some(i) = body.owners.iter().position(same) else { continue };
        let mut child = parent.clone();
        child.extend(c.levels[..depth].iter().map(local));
        let (p, q) = (world_position(&child), world_rotation(&child));
        child.truncate(parent.len() + 1);
        let (position, rotation) = (inverse_transform_point(&parent, p), local_for_world(&child, q));
        let mut levels = chain.to_vec();
        levels.push(Trs { position, rotation, scale: c.levels[depth - 1].scale });
        levels.extend_from_slice(&c.levels[depth..]);
        body.shapes[i] = super::car_body_live::shape_words(c, &levels, chain)?;
    }
    prefab.colliders.iter().filter(mine).try_for_each(|_| body.update_mass_distribution_com(body.unity_com))
}
