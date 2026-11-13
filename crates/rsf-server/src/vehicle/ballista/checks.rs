//! The physics checks a gun runs from its node poses (layer mask 1503731969): ground under the
//! wheels, side blockers, the mount anchor's ground snap, and the bounds sweep of a rotation;
//! the rider's sight of the muzzle (`CanSeeFirePoint`, its own mask).

use bevy_ecs::prelude::*;
use rsf_physics::vanilla::Obb;
use rsf_physics::{Hit, Quat, QueryFilter, Vec3, v3};

use super::Gun;
use super::pose::{self, UP, chain, forward_of, position, rotation, transform_point, up_of};
use crate::entity::{Networkable, bounds};
use crate::math::mathf;
use crate::probe::{self, Site, V};
use crate::math::unity::{self as u, transform};
use crate::physics::Physics;
use crate::truth::ballista_fields::GunKind;

pub const MASK: i32 = 1_503_731_969;

fn wide(v: f32) -> f64 {
    v as f64
}

fn sphere_cast(world: &World, origin: Vec3, radius: f32, dir: Vec3, max: f32) -> Option<Hit> {
    let phys = world.get_resource::<Physics>()?;
    phys.world.spherecast(origin, dir, radius, max, &QueryFilter::mask(MASK))
}

/// `Physics.Linecast(a, b, mask)`.
fn linecast(world: &World, a: Vec3, b: Vec3) -> bool {
    let Some(phys) = world.get_resource::<Physics>() else { return false };
    let d = b - a;
    let len = u::magnitude(d);
    len > 0.0 && phys.world.raycast(a, u::normalized_v(d), len, &QueryFilter::mask(MASK)).is_some()
}

/// port: BallistaGun.HasGround + Cannon.HasGround (a Cannon's or Mortar's linecast from
/// `middleGroundCheck` must miss first).
#[crate::probe::hit]
pub fn has_ground(world: &World, e: Entity, gun: &Gun, node: usize) -> bool {
    let c = chain(world, e, gun, node);
    let up = up_of(&c);
    let lift = up * 0.6;
    let at = transform::world_position(&c);
    let middle = gun.def.nodes.middle_ground_check.filter(|_| gun.def.fields.kind != GunKind::Ballista);
    if let Some(mid) = middle
        && linecast(world, position(world, e, gun, mid) + lift, at + lift)
    {
        return false;
    }
    sphere_cast(world, at + lift, 0.5, -up, 1.0).is_some_and(|h| h.normal.y > 0.0)
}

/// port: BallistaGun.CanRotateInDirection (+ HasColliderBlockingRotation)
#[crate::probe::hit]
pub fn can_rotate_in_direction(world: &World, e: Entity, gun: &Gun, rotating_left: bool) -> bool {
    let p = probe::call(world, "BallistaGun.CanRotateInDirection", |w| {
        pose::probe_site(w, e, vec![("rotatingLeft", rotating_left.into())])
    });
    let (check, sides) = if rotating_left {
        (gun.def.left_ground, &gun.def.nodes.left_side_checks)
    } else {
        (gun.def.right_ground, &gun.def.nodes.right_side_checks)
    };
    if !has_ground(world, e, gun, check) {
        return probe::ret(p, false);
    }
    let clear = !gun.def.fields.run_side_checks
        || sides.iter().all(|&s| {
            let c = chain(world, e, gun, s);
            sphere_cast(world, transform::world_position(&c), 0.05, forward_of(&c), 0.2).is_none()
        });
    probe::ret(p, clear)
}

/// port: BallistaGun.MoveMountAnchor — snaps the anchor to ground found within half a metre of
/// its prefab height.
#[crate::probe::hit]
pub fn move_mount_anchor(world: &World, e: Entity, gun: &mut Gun) {
    let _probe = probe::call(world, "BallistaGun.MoveMountAnchor", |w| {
        pose::probe_site(w, e, vec![
            ("this.mountAnchor.position", position(w, e, gun, gun.def.mount_anchor).into()),
            ("this.mountAnchor.localPosition", gun.pose.anchor.into()),
        ])
    });
    let anchor = gun.def.mount_anchor;
    let Some(parent) = gun.def.nodes.nodes[anchor].parent else { return };
    let c = chain(world, e, gun, parent);
    let original = gun.def.nodes.nodes[anchor].local.position;
    let origin = transform_point(&c, original) + UP * 0.8;
    let Some(hit) = sphere_cast(world, origin, 0.05, v3(0.0, -1.0, 0.0), 2.0) else { return };
    if std::env::var_os("RSF_ANCHOR_DBG").is_some() {
        let geom = match hit.collider {
            rsf_physics::ColliderRef::Dynamic(h) => world.resource::<Physics>().world.dynamic(h).map(|c| format!("{:?}", c.geom)),
            _ => None,
        };
        eprintln!("ANCHOR {:?} {:?} owner {:?} layer {:?} d {:08x} pt {:08x} geom {:?}", origin, hit.collider, hit.owner, hit.layer, hit.distance.to_bits(), hit.point.y.to_bits(), geom);
    }
    let y2 = transform_point(&c, original).y;
    if (hit.point.y - y2).abs() < 0.5 {
        gun.pose.anchor = transform::inverse_transform_point(&c, hit.point);
    }
}

/// `rotatingTransform.rotation = q`
fn set_rotation(world: &World, e: Entity, gun: &mut Gun, node: usize, q: Quat) {
    let local = transform::local_for_world(&chain(world, e, gun, node), q);
    let def = gun.def.clone();
    gun.pose.set_local_rotation(&def, node, local);
}

/// The rotation being swept: its start, the pivot, and the pitch node's pose.
struct Sweep<'a> {
    world: &'a World,
    gun: &'a Gun,
    start: Quat,
    target: Quat,
    inverse_start: Quat,
    pivot: Vec3,
    pitch_position: Vec3,
    pitch_rotation: Quat,
    ignore: u64,
}

impl Sweep<'_> {
    /// port: BallistaGun.TryRotate — its CheckRotationStep
    #[crate::probe::hit]
    fn step(&self, from: f32, to: f32, padding: f32, remaining: u32) -> bool {
        let mid = ((wide(from) + wide(to)) * 0.5) as f32;
        let q = u::mul(u::slerp(self.start, self.target, mid), self.inverse_start);
        let at = self.pivot + u::rotate(q, self.pitch_position - self.pivot);
        if self.clear(at, u::mul(q, self.pitch_rotation), padding) {
            return true;
        }
        if remaining == 0 {
            return false;
        }
        let half = (wide(padding) * 0.5) as f32;
        self.step(from, mid, half, remaining - 1) && self.step(mid, to, half, remaining - 1)
    }

    /// port: BallistaGun.CheckBallistaBounds — no area check overlaps anything but the gun.
    #[crate::probe::hit]
    fn clear(&self, at: Vec3, rot: Quat, padding: f32) -> bool {
        let Some(phys) = self.world.get_resource::<Physics>() else { return true };
        let amount = ((wide(padding) * 2.0) as f32 as f64 * 0.5) as f32;
        self.gun.def.nodes.area_checks.iter().all(|b| {
            let mut b = *b;
            b.extents = b.extents + v3(amount, amount, amount);
            let obb = Obb::new(at, Vec3::ONE, rot, b);
            let volume = crate::building::geom::obb_volume(&obb);
            crate::building::vis::colliders(phys, &volume, MASK).iter().all(|h| h.owner == self.ignore)
        })
    }
}

/// port: BallistaGun.TryRotate — without bounds checks the node takes `target`; with them the
/// sweep is checked in arc steps of 2.5 cm and a blocked one stops at the last clear step.
#[crate::probe::hit]
pub fn try_rotate(world: &World, e: Entity, gun: &mut Gun, node: usize, target: Quat) -> bool {
    let local = gun.pose.local_rotation(&gun.def, node);
    let p = probe::call(world, "BallistaGun.TryRotate", |w| {
        pose::probe_site(w, e, vec![("targetRotation", target.into()), ("rotatingTransform.localRotation", local.into())])
    });
    probe::ret(p, sweep_rotate(world, e, gun, node, target))
}

fn sweep_rotate(world: &World, e: Entity, gun: &mut Gun, node: usize, target: Quat) -> bool {
    if !gun.def.fields.run_bounds_checks {
        set_rotation(world, e, gun, node, target);
        return true;
    }
    let start = rotation(world, e, gun, node);
    let pitch = gun.def.pitch;
    let sweep = Sweep {
        world,
        gun,
        start,
        target,
        inverse_start: u::inverse(start),
        pivot: position(world, e, gun, node),
        pitch_position: position(world, e, gun, pitch),
        pitch_rotation: rotation(world, e, gun, pitch),
        ignore: world.get::<Networkable>(e).map_or(0, |n| n.id.0),
    };
    let mut reach = 0.0f32;
    for b in &gun.def.nodes.area_checks {
        let to = sweep.pitch_position + u::rotate(sweep.pitch_rotation, b.center);
        let d = (wide(u::magnitude(sweep.pivot - to)) + wide(u::magnitude(b.extents))) as f32;
        reach = mathf::max(reach, d);
    }
    let k = std::f32::consts::PI / 180.0;
    let arc = (wide(u::angle(start, target)) * wide(k) * wide(reach)) as f32;
    let steps = 1.max(((wide(arc) / wide(0.025)) as f32).ceil() as i32);
    let padding = (wide(arc) / wide(steps as f32) * 0.5) as f32;
    let blocked = (1..=steps).find(|&j| {
        let from = ((wide(j as f32) - 1.0) / wide(steps as f32)) as f32;
        let to = (wide(j as f32) / wide(steps as f32)) as f32;
        !sweep.step(from, to, padding, 8)
    });
    let reached = blocked.map(|j| u::slerp(start, target, ((wide(j as f32) - 1.0) / wide(steps as f32)) as f32));
    set_rotation(world, e, gun, node, reached.unwrap_or(target));
    blocked.is_none()
}

/// `CanSeeFirePoint`'s layers.
const SIGHT_MASK: i32 = 2_162_689;

/// The rider's `eyes.center` and `eyes.position` (`EyeCenterForPlayer` / `EyePositionForPlayer`):
/// the gun's `eyeCenterOverride` / `eyePositionOverride` nodes; a dump without them, the unmounted eyes.
fn rider_eyes(world: &World, e: Entity, gun: &Gun, player: Entity) -> (Vec3, Vec3) {
    let nodes = &gun.def.nodes;
    let node = |n: Option<usize>| n.map(|n| position(world, e, gun, n));
    let eyes = node(nodes.eye).unwrap_or_else(|| bounds::eyes_position(world, player));
    let center = node(nodes.eye_center.or(nodes.eye)).unwrap_or_else(|| bounds::eyes_center(world, player));
    (center, eyes)
}

/// port: BallistaGun.CanSeeFirePoint — eye centre → eyes → muzzle, each a `LineOfSightRadius`
/// ignoring the gun.
#[crate::probe::hit]
pub fn can_see_fire_point(world: &World, e: Entity, player: Entity, radius: f32) -> bool {
    let Some(gun) = world.get::<Gun>(e) else { return false };
    let (center, eyes) = rider_eyes(world, e, gun, player);
    let muzzle = gun.def.nodes.muzzle.map(|m| position(world, e, gun, m));
    let p = probe::call(world, "BallistaGun.CanSeeFirePoint", |w| Site {
        ent: probe::ent(w, e),
        user: probe::user(w, player),
        v: vec![
            ("radius", radius.into()),
            ("player.eyes.position", eyes.into()),
            ("player.eyes.center", center.into()),
            ("this.muzzle.position", muzzle.map_or(V::Null, Into::into)),
        ],
    });
    let (Some(muzzle), Some(net)) = (muzzle, world.get::<Networkable>(e)) else { return probe::ret(p, false) };
    let Some(phys) = world.get_resource::<Physics>() else { return probe::ret(p, true) };
    let game = phys.game();
    let ignore = Some(crate::entity::colliders::owner(net.id));
    let seen = game.line_of_sight_radius(center, eyes, SIGHT_MASK, radius, 0.0, 0.0, ignore)
        && game.line_of_sight_radius(eyes, muzzle, SIGHT_MASK, radius, 0.0, 0.0, ignore);
    probe::ret(p, seen)
}

/// The pitch node's forward (`pitchTransform.forward`).
pub fn pitch_forward(world: &World, e: Entity, gun: &Gun) -> Vec3 {
    forward_of(&chain(world, e, gun, gun.def.pitch))
}

/// `base.transform.up`
pub fn self_up(world: &World, e: Entity, gun: &Gun) -> Vec3 {
    up_of(&pose::self_chain(world, e, gun))
}
