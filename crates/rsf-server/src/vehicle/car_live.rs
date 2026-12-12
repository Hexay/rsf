//! d2 (c), a car's Rigidbody colliders rebuilt from the collider library and compared with a vector's recorded body
//! (`Car::body`); run by `tests/server/tests/car_body.rs` (research/vehicles/car-sim.md § d2). Keyed on the library's part order and
//! fields, so a re-bake changes the result with no change here.

use bevy_ecs::prelude::*;
use rsf_physics::library::{PartShape, Trs};
use rsf_physics::rigid::body::Body;
use rsf_physics::rigid::shape_pose::owner;
use rsf_physics::Vec3;
use serde_json::{Value, json};

use crate::entity::Networkable;
use crate::physics::Physics;
use crate::vehicle::conditionals::body_data::BodyCollider;
use crate::vehicle::conditionals::data::ModuleData;

/// One collider as the tap's PxShapes.Owners words name it: owning entity, kind (1 box, 2 sphere, 3 capsule), centre,
/// the transform levels below the owner down to the collider's.
#[derive(Clone, Debug, PartialEq)]
pub struct Collider {
    pub owner: u64,
    pub kind: u32,
    pub center: Vec3,
    pub levels: Vec<Trs>,
}

impl Collider {
    fn key(&self) -> Vec<u32> {
        let v = |v: Vec3| [v.x, v.y, v.z].map(f32::to_bits);
        let mut k = vec![self.owner as u32, (self.owner >> 32) as u32, self.kind];
        k.extend(v(self.center));
        for l in &self.levels {
            k.extend(v(l.position));
            k.extend([l.rotation.x, l.rotation.y, l.rotation.z, l.rotation.w].map(f32::to_bits));
            k.extend(v(l.scale));
        }
        k
    }
}

/// `e` and its parented descendants, depth first, children in net id order.
fn owners(world: &mut World, e: Entity, out: &mut Vec<Entity>) {
    out.push(e);
    for c in crate::children::parented_children(world, e) {
        owners(world, c, out);
    }
}

/// The colliders on `car`'s Rigidbody as the library has them: each owner's parts in library order, owners depth
/// first from the car; mesh parts are counted apart (no owner kind for them). Every descendant is taken: an owner
/// vanilla leaves off shows in the report as ours-only.
pub fn colliders(world: &mut World, car: Entity) -> (Vec<Collider>, usize) {
    let mut ents = Vec::new();
    owners(world, car, &mut ents);
    let (mut out, mut meshes) = (Vec::new(), 0);
    for e in ents {
        let Some(n) = world.get::<Networkable>(e).map(|n| (n.id.0, n.prefab_id)) else { continue };
        let Some(parts) = world.get_resource::<Physics>().and_then(|p| p.library.prefab(n.1)).map(<[_]>::to_vec) else { continue };
        for p in parts {
            let (kind, center) = match p.shape {
                PartShape::Box { center, .. } => (1, center),
                PartShape::Sphere { center, .. } => (2, center),
                PartShape::Capsule { center, .. } => (3, center),
                PartShape::Mesh { .. } => {
                    meshes += 1;
                    continue;
                }
            };
            out.push(Collider { owner: n.0, kind, center, levels: p.chain });
        }
    }
    (out, meshes)
}

/// The recorded body's owners as [`Collider`]s, in shape order (`None`: a shape with no matched collider).
fn recorded(body: &Body) -> Vec<Option<Collider>> {
    body.owners.iter().map(|w| owner(w).map(|o| Collider { owner: o.entity, kind: o.kind, center: o.center, levels: o.levels })).collect()
}

/// Ours against `car`'s recorded body: shared, ours-only and vanilla-only colliders, the common order prefix, and the
/// recorded shapes re-derived in our order (mass round) against the recorded mass state. `None` without a body.
pub fn compare(world: &mut World, car: Entity) -> Option<Value> {
    let body = crate::vehicle::car_sync::car_body(world, car)?.clone();
    let (ours, meshes) = colliders(world, car);
    let vanilla = recorded(&body);
    let keys: Vec<Option<Vec<u32>>> = vanilla.iter().map(|c| c.as_ref().map(Collider::key)).collect();
    let mut free: Vec<bool> = vec![true; keys.len()];
    let mut placed = Vec::new();
    let mut ours_only = Vec::new();
    for c in &ours {
        let k = c.key();
        match keys.iter().enumerate().position(|(i, v)| free[i] && v.as_ref() == Some(&k)) {
            Some(i) => {
                free[i] = false;
                placed.push(i);
            }
            None => ours_only.push(json!({"owner": c.owner, "kind": c.kind})),
        }
    }
    let vanilla_only: Vec<Value> = vanilla
        .iter()
        .zip(&free)
        .filter(|(_, f)| **f)
        .map(|(c, _)| c.as_ref().map_or(json!("no owner"), |c| json!({"owner": c.owner, "kind": c.kind})))
        .collect();
    let prefix = placed.iter().enumerate().take_while(|(i, at)| i == *at).count();
    Some(json!({
        "vanilla": vanilla.len(), "ours": ours.len(), "meshes": meshes, "matched": placed.len(),
        "ours_only": ours_only, "vanilla_only": vanilla_only, "order_prefix": prefix,
        "order_equal": vanilla_only.is_empty() && ours_only.is_empty() && prefix == placed.len(),
        "mass": mass_in_order(&body, &placed),
        "pose": pose_check(world, car, &body),
    }))
}

/// The truth collider (carbodies.json) a recorded owner names: its owner entity's prefab, kind, centre and levels.
fn truth_collider<'a>(world: &'a World, o: &rsf_physics::rigid::shape_pose::Owner) -> Option<&'a BodyCollider> {
    let e = crate::farming::entity_of(world, o.entity)?;
    let prefab = world.get::<Networkable>(e)?.prefab_id;
    let list = &world.get_resource::<ModuleData>()?.bodies.get(&prefab)?.colliders;
    let bits = |v: Vec3| [v.x, v.y, v.z].map(f32::to_bits);
    let key = |l: &[Trs]| l.iter().flat_map(|t| bits(t.position).into_iter().chain([t.rotation.x, t.rotation.y, t.rotation.z, t.rotation.w].map(f32::to_bits)).chain(bits(t.scale))).collect::<Vec<_>>();
    let want = key(&o.levels);
    list.iter().find(|c| c.shape.kind() == o.kind && bits(c.shape.center()) == bits(o.center) && key(&c.levels) == want)
}

/// Each recorded shape's words re-derived from truth carbodies.json and the transforms (`attach::shape_words`) against
/// its recorded words, per collider kind: `[equal, differ, no truth]` for flags, pose and geometry, plus up to 3 differing
/// samples per kind.
fn pose_check(world: &World, car: Entity, body: &Body) -> Value {
    let body_chain = crate::vehicle::car_sync::chain(world, car);
    let mut counts: std::collections::BTreeMap<String, [usize; 3]> = Default::default();
    let mut samples: Vec<Value> = Vec::new();
    let hex = |w: &[u32]| w.iter().map(|b| format!("{b:08x}")).collect::<Vec<_>>().join(" ");
    for (i, w) in body.owners.iter().enumerate() {
        let Some(o) = owner(w) else { continue };
        let rec = &body.shapes[i];
        let ours = crate::farming::entity_of(world, o.entity).zip(truth_collider(world, &o)).and_then(|(e, c)| {
            let mut collider = crate::vehicle::car_sync::chain(world, e);
            collider.extend(o.levels.iter().copied());
            super::car_body_live::shape_words(c, &collider, &body_chain).ok()
        });
        let parts = [("flags", 0..2), ("pose", 2..9), ("geom", 9..rec.len())];
        for (name, r) in parts {
            let slot = match &ours {
                None => 2,
                Some(w) => usize::from(w.get(r.clone()) != rec.get(r.clone())),
            };
            counts.entry(format!("{}/{name}", o.kind)).or_default()[slot] += 1;
        }
        if let Some(w) = &ours
            && w != rec
            && samples.iter().filter(|s| s["kind"] == o.kind).count() < 3
        {
            samples.push(json!({"kind": o.kind, "shape": i, "rec": hex(rec), "ours": hex(w)}));
        }
    }
    json!({"counts": counts, "samples": samples})
}

/// [`compare`] over each pre node carrying `rigidBody.PxShapes` and a `Car::body`, keyed by its net id (a
/// `ServerPort::check` body).
pub fn check(world: &mut World, v: &rsf_vectors::Vector) -> Result<Option<Value>, String> {
    let mut out = serde_json::Map::new();
    for id in v.pre.nodes.iter().filter(|n| n.v.contains_key("rigidBody.PxShapes")).filter_map(|n| n.id) {
        let e = crate::farming::entity_of(world, id).ok_or_else(|| format!("car {id}: no entity"))?;
        if let Some(r) = compare(world, e) {
            out.insert(id.to_string(), r);
        }
    }
    Ok(Some(Value::Object(out)))
}

/// The recorded shapes in `order` (indices into them), one mass round, against the recorded inverse mass, inverse
/// inertia and mass frame: "equal", the differing fields, or why it can't run (a partial match).
fn mass_in_order(body: &Body, order: &[usize]) -> Value {
    if order.len() != body.shapes.len() {
        return json!("partial match");
    }
    let mut b = body.clone();
    b.shapes = order.iter().map(|&i| body.shapes[i].clone()).collect();
    b.owners = order.iter().map(|&i| body.owners[i].clone()).collect();
    if let Err(e) = b.update_mass_distribution() {
        return json!(e);
    }
    let bits = |v: Vec3| [v.x, v.y, v.z].map(f32::to_bits);
    let q = |p: &rsf_physics::rigid::closest::Pose| [p.q.x, p.q.y, p.q.z, p.q.w].map(f32::to_bits);
    let mut diff = Vec::new();
    if b.inv_mass.to_bits() != body.inv_mass.to_bits() {
        diff.push("invMass");
    }
    if bits(b.inv_inertia) != bits(body.inv_inertia) {
        diff.push("invInertia");
    }
    if q(&b.cmass) != q(&body.cmass) || bits(b.cmass.p) != bits(body.cmass.p) {
        diff.push("cmass");
    }
    if diff.is_empty() { json!("equal") } else { json!(diff) }
}
