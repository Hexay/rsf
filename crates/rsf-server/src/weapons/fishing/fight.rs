//! `BaseFishingRod.CatchProcessBudgeted` after the bite: the fish's moods, the player's pull, the line's strain.

use std::sync::Arc;

use bevy_ecs::prelude::*;
use rsf_ai::math::remap_clamped;
use rsf_physics::Vec3;

use super::catch::Line;
use super::land::land;
use super::{CatchState, FISH_CATCH_DISTANCE, FailReason, MAX_CAST_DISTANCE, bobber, reset_line, rod_mut, rod_of};
use crate::base::flags::{RESERVED1, RESERVED6, RESERVED7, RESERVED8};
use crate::conn::convars::flag;
use crate::deployable::ctx::{Args, flags, now, rpc_group, set_local, update};
use crate::entity::bounds::world_frame;
use crate::entity::player::{Player, buttons};
use crate::entity::player_eyes::head_right;
use crate::math::mathf::move_towards;
use crate::math::unity::builtins::neg_v;
use crate::math::unity::{distance_v, dot_v, normalized_v, sub_v};
use crate::modifiers::{PlayerModifiers, Type};
use crate::rand::{range, range_int};
use crate::truth::ItemDefinitions;
use crate::truth::fishable::Fishable;

const SITE: &str = "BaseFishingRod.CatchProcessBudgeted";
/// fishing_rod.entity's `GlobalStrainSpeedMultiplier`.
const GLOBAL_STRAIN_SPEED: f32 = 0.75;
const STRAIN_MAX: f32 = 6.0;
const GIVE_UP: f32 = 120.0;

/// `FishState`; 0 rests.
pub mod fish_state {
    pub const PULLING_LEFT: i32 = 1;
    pub const PULLING_RIGHT: i32 = 2;
    pub const PULLING_BACK: i32 = 4;
}
use fish_state::{PULLING_BACK, PULLING_LEFT, PULLING_RIGHT};

/// What the player's buttons ask of the line.
#[derive(Debug, Clone, Copy, Default)]
pub struct Pull {
    pub left: bool,
    pub right: bool,
    pub back: bool,
}

impl Pull {
    fn any(self) -> bool {
        self.left || self.right || self.back
    }
}

fn wide(v: f32) -> f64 {
    f64::from(v)
}

/// One frame of the fight. Vanilla's outer `FlagsUpdateScope` closes here: one update for a frame's flag changes.
pub fn fight(world: &mut World, rod: Entity, line: &Line) {
    let old = flags(world, rod);
    if let Some(reason) = fight_frame(world, rod, line) {
        reset_line(world, rod, reason);
        return;
    }
    if flags(world, rod) != old {
        update(world, rod);
    }
}

fn fight_frame(world: &mut World, rod: Entity, line: &Line) -> Option<FailReason> {
    // TODO(exact): `FallbackFish`, whose values are in no truth file: its line idles until the bobber times out.
    let fish = hooked(world, rod)?;
    let before = rod_mut(world, rod).fish_state;
    change_state(world, rod, line);
    let t = now(world);
    if t - rod_mut(world, rod).hooked_at > GIVE_UP {
        return Some(FailReason::TimeOut);
    }
    let pull = input(world, rod, line);
    let boost = world.get::<PlayerModifiers>(line.player).map_or(1.0, |m| m.get_value(Type::FISHING_BOOST, 1.0));
    let state = rod_mut(world, rod).fish_state;
    let state = bobber::movement_update(world, line.bobber, pull, state, line.at, &fish, boost);
    rod_mut(world, rod).fish_state = state;

    let rate = strain_rate(pull, state, fish.strain_modifier, boost);
    let dt = bobber::delta(world);
    let r = rod_mut(world, rod);
    r.strain = if pull.any() {
        (wide(r.strain) + wide(dt) * wide(rate)) as f32
    } else {
        move_towards(r.strain, 0.0, (wide(dt) * 1.5) as f32)
    };
    let strain = r.strain;
    let share = strain / STRAIN_MAX;
    let due = t - r.strain_sent > 0.4;
    set_local(world, rod, RESERVED1, pull.any() && share > 0.25);
    if due || before != state {
        rpc_group(world, rod, "Client_UpdateFishState", Args::new().i32(state).f32(share));
        rod_mut(world, rod).strain_sent = t;
    }
    if strain > 7.0 || flag(world, "basefishingrod.forcefail", false) {
        return Some(FailReason::TensionBreak);
    }
    if line.distance <= FISH_CATCH_DISTANCE || flag(world, "basefishingrod.forcesuccess", false) {
        let target = rod_mut(world, rod).last_fish?;
        land(world, rod, line, target);
    }
    None
}

/// `fishableModifier`, with `lastFish` always the same one.
fn hooked(world: &World, rod: Entity) -> Option<Arc<Fishable>> {
    world.resource::<ItemDefinitions>().get(rod_of(world, rod)?.last_fish?)?.fishable.clone()
}

/// `nextFishStateChange` ran out: a pulling fish rests, a resting one pulls. A tired one pulls shorter.
fn change_state(world: &mut World, rod: Entity, line: &Line) {
    let t = now(world);
    let r = rod_mut(world, rod);
    if r.next_change - t >= 0.0 {
        return;
    }
    let pulling = r.fish_state != 0;
    let tired = remap_clamped(bobber::tire(world, line.bobber), 0.0, 20.0, 0.0, 1.0);
    let (state, wait) = if pulling {
        (0, (wide(range(world, SITE, 2.0, 4.0)) * (wide(tired) + 1.0)) as f32)
    } else {
        let wait = (wide(range(world, SITE, 3.0, 7.0)) * (1.0 - wide(tired))) as f32;
        let mut state = if range_int(world, SITE, 0, 100) < 50 { PULLING_LEFT } else { PULLING_RIGHT };
        if range_int(world, SITE, 0, 100) > 60 && distance_v(line.end, line.at) < MAX_CAST_DISTANCE - 2.0 {
            state |= PULLING_BACK;
        }
        (state, wait)
    };
    let r = rod_mut(world, rod);
    r.fish_state = state;
    r.next_change = t + wait;
}

/// The buttons, shown on the rod, less the pulls the bobber's side refuses.
fn input(world: &mut World, rod: Entity, line: &Line) -> Pull {
    let held = world.get::<Player>(line.player).map_or(0, |p| p.buttons.0);
    let down = |b: i32| held & b == b;
    let mut pull = Pull { left: down(buttons::LEFT), right: down(buttons::RIGHT), back: has_reel_in_input(held) };
    if pull.left && pull.right {
        pull.left = false;
        pull.right = false;
    }
    update_flags(world, rod, pull);
    if pull.left || pull.right {
        let right = head_right(world, line.player);
        pull.left = pull.left && allow_pull_in_direction(world, rod, neg_v(right), line.end);
        pull.right = pull.right && allow_pull_in_direction(world, rod, right, line.end);
    }
    pull
}

/// port: BaseFishingRod.HasReelInInput
#[crate::probe::hit]
fn has_reel_in_input(held: i32) -> bool {
    held & buttons::BACKWARD != 0 || held & buttons::FIRE_PRIMARY != 0
}

/// port: BaseFishingRod.UpdateFlags — local; the caller sends the change.
#[crate::probe::hit]
pub fn update_flags(world: &mut World, rod: Entity, pull: Pull) {
    let catching = rod_of(world, rod).is_some_and(|r| r.state == CatchState::Catching);
    set_local(world, rod, RESERVED6, catching && pull.left);
    set_local(world, rod, RESERVED7, catching && pull.right);
    set_local(world, rod, RESERVED8, catching && pull.back);
}

/// port: BaseFishingRod.AllowPullInDirection — TODO(exact): the rod's bone-posed `transform.position`.
#[crate::probe::hit]
fn allow_pull_in_direction(world: &World, rod: Entity, dir: Vec3, bobber: Vec3) -> bool {
    let at = world_frame(world, rod).0;
    dot_v(dir, normalized_v(sub_v(Vec3 { y: at.y, ..bobber }, at))) < 0.0
}

/// Strain per second (`num4`).
fn strain_rate(pull: Pull, state: i32, fish: f32, boost: f32) -> f32 {
    let has = |s: i32| state & s == s;
    let mut rate: f32 = if pull.any() { 0.5 } else { 0.0 };
    if state != 0 && pull.any() {
        if has(PULLING_BACK) && pull.back {
            rate = 1.5;
        } else if (has(PULLING_LEFT) || has(PULLING_RIGHT)) && pull.back {
            rate = 1.2;
        } else if has(PULLING_LEFT) && pull.right || has(PULLING_RIGHT) && pull.left {
            rate = 0.8;
        }
    }
    if pull.back && state != 0 {
        rate += 1.0;
    }
    rate = (wide(rate) * (wide(fish) * wide(GLOBAL_STRAIN_SPEED))) as f32;
    (wide(rate) - (wide(boost) - 1.0)) as f32
}
