//! The CH47's `rsf.dumpev` tokens (tools/tap ScenarioCh47.cs, same names and order), its riders'
//! lines (pose local to the CH47) and the hackable crate's fields.

use bevy_ecs::prelude::*;
use rsf_physics::Vec3 as PVec3;

use super::Ch47;
use super::brain::{ORDER, State};

fn f(v: f32) -> String {
    format!("0x{:08x}", v.to_bits())
}

fn v(p: PVec3) -> String {
    format!("{},{},{}", f(p.x), f(p.y), f(p.z))
}

fn b(x: bool) -> String {
    if x { "True" } else { "False" }.into()
}

fn name(s: State) -> &'static str {
    match s {
        State::Idle => "Idle",
        State::Patrol => "Patrol",
        State::Orbit => "Orbit",
        State::Egress => "Egress",
        State::DropCrate => "DropCrate",
        State::Land => "Land",
    }
}

/// The tokens after the common `ev` fields.
pub fn tokens(h: &Ch47) -> String {
    let i = h.input;
    let br = &h.brain;
    let mut t: Vec<String> = [
        ("numCrates", h.num_crates.to_string()),
        ("shouldLand", b(h.should_land)),
        ("landingTarget", v(h.landing_target)),
        ("aimDirOverride", b(h.aim_override)),
        ("_aimDirection", v(h.aim_dir)),
        ("_moveTarget", v(h.move_target)),
        ("altOverride", f(h.alt_override)),
        ("currentDesiredAltitude", f(h.desired_alt)),
        ("altitudeProtection", b(h.alt_protection)),
        ("hoverHeight", f(h.hover_height)),
        ("currentThrottle", f(h.throttle)),
        ("avgThrust", f(h.avg_thrust)),
        ("avgTerrainHeight", f(h.avg_terrain)),
        ("hoverForceScale", f(h.hover_force_scale)),
        ("in.throttle", f(i.throttle)),
        ("in.roll", f(i.roll)),
        ("in.yaw", f(i.yaw)),
        ("in.pitch", f(i.pitch)),
        ("vel", v(h.vel)),
        ("angvel", v(h.angvel)),
        ("parented", h.parented.len().to_string()),
        ("state", br.current.map_or(0, State::id).to_string()),
        ("mip", v(br.mip)),
        ("age", f(br.age)),
    ]
    .iter()
    .map(|(k, x)| format!("{k}={x}"))
    .collect();
    for (k, s) in ORDER.iter().enumerate() {
        let tm = br.times[k];
        let extra = match s {
            State::DropCrate => format!(",{}", f(br.next_drop)),
            State::Egress => format!(",{},{}", b(br.killing), b(br.egress_alt)),
            State::Land => format!(",{},{},{},{}", f(br.landed_for), f(br.last_land), f(br.landing_height), f(br.next_dismount)),
            _ => String::new(),
        };
        t.push(format!("{}={},{}{extra}", name(*s), f(tm.in_state), f(tm.last_exit)));
    }
    t.push(format!("visited={}", br.visited.iter().map(|&p| v(p)).collect::<Vec<_>>().join(";")));
    t.join(" ")
}

/// A rider's fields after its type (ScenarioCh47.Line): an NPC on one of a CH47's seats, its pose
/// local to the CH47, flags, `ch47`, health, lifestate.
pub fn rider(world: &World, c: Entity) -> Option<Vec<String>> {
    if !crate::npc::is(world, c) {
        return None;
    }
    let m = world.get::<crate::vehicle::mount::Mounted>(c)?;
    let h = world.get::<Ch47>(m.root)?;
    let p: PVec3 = crate::entity::bounds::position(world, c)?.into();
    let r = crate::vehicle::mount::anchor_rotation(world, m.seat);
    let root = crate::math::unity::transform::local(h.pos, h.rot);
    let lp = crate::math::unity::transform::inverse_transform_point(&[root], p);
    let lr = crate::math::unity::mul(crate::math::unity::inverse(h.rot), r);
    let mut out: Vec<String> = [lp.x, lp.y, lp.z, lr.x, lr.y, lr.z, lr.w].map(f).to_vec();
    out.push(crate::base::flags::get(world, c).to_string());
    out.push("ch47".into());
    out.push(f(crate::combat::state::health(world, c)));
    out.push(i32::from(crate::combat::state::is_dead(world, c)).to_string());
    Some(out)
}

/// A hackable crate's fields after its flags: `isLootable wasDropped hasLanded hackSeconds items`.
pub fn hackable(world: &World, e: Entity) -> Option<Vec<String>> {
    let (lootable, dropped, landed, secs) = crate::loot::hackable::dump_state(world, e)?;
    Some(vec![b(lootable), b(dropped), b(landed), f(secs), crate::events::dump::loot(world, e)])
}
