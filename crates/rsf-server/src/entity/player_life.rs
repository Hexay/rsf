//! BasePlayer's life-story writers beyond the per-frame counters (`life_story`): kills and
//! weapon stats. Hurt/heal totals are kept inline (`combat::state::set_any_health`).

use bevy_ecs::prelude::*;

use super::life_story::LifeStory;
use super::player::Player;
use rsf_proto::generated::protobuf::PlayerLifeStoryWeaponStats as WeaponStats;

fn story(world: &mut World, player: Entity) -> Option<&mut LifeStory> {
    world.get_mut::<Player>(player)?.into_inner().life_story.as_mut()
}

/// `lifeStory.weaponStats`: a player's live story, else a player-type NPC's record (`npc::disk_state`).
fn weapon_stats(world: &mut World, e: Entity) -> Option<&mut Vec<WeaponStats>> {
    if world.get::<Player>(e).is_some() {
        return story(world, e).map(|s| &mut s.weapon_stats);
    }
    crate::npc::disk_state::life_story(world, e).map(|l| &mut l.weapon_stats)
}

fn is(world: &World, e: Entity, class: &str) -> bool {
    world
        .get::<super::Networkable>(e)
        .and_then(|n| world.resource::<crate::truth::Prefabs>().get(n.prefab_id))
        .is_some_and(|p| p.is(class))
}

/// port: BasePlayer.LifeStoryKill
#[crate::probe::hit]
pub fn life_story_kill(world: &mut World, player: Entity, killed: Entity) {
    let scientist = is(world, killed, "ScientistNPC") || is(world, killed, "ScientistNPC2");
    let killed_player = world.get::<Player>(killed).is_some() || is(world, killed, "BasePlayer");
    let animal = is(world, killed, "BaseAnimalNPC") || is(world, killed, "SnakeHazard") || is_animal_npc2(world, killed);
    let Some(s) = story(world, player) else { return };
    if scientist {
        s.killed_scientists += 1;
    } else if killed_player {
        s.killed_players += 1;
    } else if animal {
        s.killed_animals += 1;
    }
}

/// `killed is BaseNPC2 { IsAnimal: true }`.
fn is_animal_npc2(world: &World, e: Entity) -> bool {
    // TODO(exact): needs BaseNPC2.IsAnimal; every BaseNPC2 ours spawns is an animal.
    is(world, e, "BaseNPC2")
}

fn weapon_stat(world: &mut World, player: Entity, with_weapon: Entity, f: impl FnOnce(&mut WeaponStats)) {
    let name = world.get::<super::Networkable>(with_weapon).map_or_else(String::new, |n| crate::combat::attacker_info::short_prefab_name(world, n.prefab_id));
    let Some(stats) = weapon_stats(world, player) else { return };
    if let Some(w) = stats.iter_mut().find(|w| w.weapon_name.as_deref() == Some(name.as_str())) {
        return f(w);
    }
    let mut w = WeaponStats { weapon_name: Some(name), ..Default::default() };
    f(&mut w);
    stats.push(w);
}

/// port: BasePlayer.LifeStoryShotFired
#[crate::probe::hit]
pub fn life_story_shot_fired(world: &mut World, player: Entity, with_weapon: Entity) {
    weapon_stat(world, player, with_weapon, |w| w.shots_fired += 1);
}

/// port: BasePlayer.LifeStoryShotHit
#[crate::probe::hit]
pub fn life_story_shot_hit(world: &mut World, player: Entity, with_weapon: Option<Entity>) {
    if let Some(w) = with_weapon {
        weapon_stat(world, player, w, |s| s.shots_hit += 1);
    }
}

/// The `OnAttacked` tail of BasePlayer, BaseNPC2 and BaseAnimalNPC: the initiating player's
/// [`life_story_shot_hit`] unless the damage is melee.
pub fn attacker_shot_hit(world: &mut World, info: &crate::combat::hit::HitInfo) {
    if let Some(a) = info.initiator.filter(|&a| world.get::<super::player::Player>(a).is_some())
        && !info.damage_types.is_melee_type()
    {
        life_story_shot_hit(world, a, info.projectile_weapon());
    }
}

/// port: BasePlayer.LifeStoryStart — a fresh life story born now (its `wipeId` is the save's,
/// `persist::player_disk::life_story_proto`); the presence state goes out again. A player-type NPC's
/// goes in its loaded record (`npc::disk_state`).
#[crate::probe::hit]
pub fn life_story_start(world: &mut World, player: Entity) {
    let time_born = crate::persist::epoch_now(world);
    match world.get_mut::<Player>(player) {
        Some(mut p) => p.life_story = Some(LifeStory { time_born, sent_category: None, ..Default::default() }),
        None => crate::npc::disk_state::life_story_start(world, player, time_born),
    }
}

/// port: BasePlayer.DelayedTeamUpdate — `UpdateTeam(currentTeam)`.
#[crate::probe::hit]
pub fn delayed_team_update(world: &mut World, player: Entity) {
    let team = crate::teams::current_team(world, player);
    crate::teams::update::update_team(world, player, team);
}
