//! `Planner.HasLineOfSight`: eyes centre → eyes → ray origin → the deploy point, padded by the
//! LOS radius (`antihack.build_losradius` 0.01) or, onto a socket, along the Construction layer
//! only. The static overload (alternative LOS points) runs inside `UpdatePlacement`.

use rsf_physics::Vec3;

use super::Cx;
use super::defs::Construction;
use super::geom::{magnitude, normalized, rot};
use super::target::{Placement, Target};
use crate::entity::bounds::{eyes_center, eyes_position};
use crate::entity::inventory::PlayerInventory;
use crate::probe::{self, Site, V};

/// Both overloads; the static one has no player (vanilla records its watch paths through
/// `player` as null).
const FN: &str = "Planner.HasLineOfSight";

/// `antihack.build_losradius` / `build_losradius_sleepingbag` (convars.json defaults).
const LOS_RADIUS: f32 = 0.01;
const LOS_RADIUS_SLEEPING_BAG: f32 = 0.3;
/// `2162688 | Terrain (build_terraincheck) | Vehicle_Large (build_vehiclecheck)`.
const LOS_MASK: i32 = 2_162_688 | 0x80_0000 | 0x800_0000;
const SOCKET_MASK: i32 = 2_097_152;
/// `DeployShell.LineOfSightPadding`.
const SHELL_PADDING: f32 = 0.025;

struct Los {
    to: Vec3,
    radius: f32,
    padding: f32,
    mask: i32,
}

/// The shared prologue: the end point, radius, padding and mask.
fn setup(cx: &Cx, deploy: Vec3, target: &Target, c: &Construction) -> Los {
    let (mut radius, mut padding, mut mask) = (LOS_RADIUS, LOS_RADIUS + 0.01, LOS_MASK);
    if target.socket.is_some() {
        (radius, padding, mask) = (0.0, 0.5, SOCKET_MASK);
    }
    if c.is_sleeping_bag {
        (radius, padding, mask) = (
            LOS_RADIUS_SLEEPING_BAG,
            LOS_RADIUS_SLEEPING_BAG + 0.01,
            LOS_MASK,
        );
    }
    let mut to = deploy;
    if radius > 0.0 {
        to = to + normalized(target.normal) * radius;
    }
    let shell = target
        .entity
        .as_ref()
        .and_then(|t| cx.defs.get(t.prefab_id))
        .is_some_and(|tc| tc.has_shell);
    if shell {
        to = to + normalized(target.normal) * SHELL_PADDING;
    }
    Los {
        to,
        radius,
        padding,
        mask,
    }
}

/// The first two legs: eyes centre → eyes → ray origin.
fn eyes_clear(cx: &Cx, target: &Target, l: &Los) -> bool {
    let g = cx.game();
    let (center, eyes) = (
        eyes_center(cx.world, target.player),
        eyes_position(cx.world, target.player),
    );
    g.line_of_sight_radius(center, eyes, l.mask, l.radius, 0.0, 0.0, None)
        && g.line_of_sight_radius(eyes, target.ray_origin, l.mask, l.radius, 0.0, 0.0, None)
}

/// port: Planner.HasLineOfSight(BasePlayer, Vector3, Construction.Target, Construction)
#[crate::probe::hit]
pub fn has_line_of_sight(cx: &Cx, deploy: Vec3, target: &Target, c: &Construction) -> bool {
    let probe = probe::call(cx.world, FN, |w| {
        let player = target.player;
        Site {
            ent: w.get::<PlayerInventory>(player).and_then(|i| i.active()).map(|i| i.held_entity),
            user: probe::user(w, player),
            v: vec![
                ("player", V::ent(w, player)),
                ("deployPos", deploy.into()),
                ("player.eyes.position", eyes_position(w, player).into()),
                ("player.eyes.center", eyes_center(w, player).into()),
                ("target.ray.origin", target.ray_origin.into()),
            ],
        }
    });
    let l = setup(cx, deploy, target, c);
    let ok = eyes_clear(cx, target, &l)
        && cx.game().line_of_sight_radius(
            target.ray_origin,
            l.to,
            l.mask,
            l.radius,
            0.0,
            l.padding,
            None,
        );
    if !ok && tracing::enabled!(target: "rsf_server::building::los", tracing::Level::DEBUG) {
        log_blocker(cx, target, &l);
    }
    probe::ret(probe, ok)
}

/// The first collider on a blocked leg (eyes centre → eyes → ray origin → deploy point).
fn log_blocker(cx: &Cx, target: &Target, l: &Los) {
    let g = cx.game();
    let (center, eyes) = (eyes_center(cx.world, target.player), eyes_position(cx.world, target.player));
    let legs = [(center, eyes, 0.0), (eyes, target.ray_origin, 0.0), (target.ray_origin, l.to, l.padding)];
    let hit = legs.iter().enumerate().find_map(|(leg, &(a, b, pad))| {
        let d = b - a;
        g.trace(a, normalized(d), l.radius, magnitude(d) - pad, l.mask, None).map(|h| (leg, h))
    });
    if let Some((leg, h)) = hit {
        tracing::debug!(
            target: "rsf_server::building::los",
            "LOS blocked: leg {leg} at {:?}, collider (layer, owner) {:?}",
            h.point,
            cx.phys.world.describe(h.collider)
        );
    }
}

/// port: Planner.HasLineOfSight(ref Construction.Placement, Construction, Construction.Target)
/// — onto a socket, any alternative LOS point the origin sees unobstructed also passes.
#[crate::probe::hit]
pub fn placement_has_line_of_sight(
    cx: &Cx,
    p: &Placement,
    c: &Construction,
    target: &Target,
) -> bool {
    let probe = probe::call(cx.world, FN, |_| Site {
        ent: None,
        user: None,
        v: vec![("target.ray.origin", target.ray_origin.into())],
    });
    probe::ret(probe, placement_los(cx, p, c, target))
}

fn placement_los(cx: &Cx, p: &Placement, c: &Construction, target: &Target) -> bool {
    let deploy = target.world_position().unwrap_or(target.position);
    let l = setup(cx, deploy, target, c);
    if !eyes_clear(cx, target, &l) {
        return false;
    }
    let ok = cx.game().line_of_sight_radius(
        target.ray_origin,
        l.to,
        l.mask,
        l.radius,
        0.0,
        l.padding,
        None,
    );
    if !ok && target.socket.is_some() && !c.alternative_los.is_empty() {
        return c.alternative_los.iter().any(|&v| {
            let d = p.position + rot(p.rotation, v) - target.ray_origin;
            super::rays::raycast(cx, target.ray_origin, normalized(d), magnitude(d), l.mask)
                .is_none()
        });
    }
    ok
}
