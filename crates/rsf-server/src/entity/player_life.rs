//! BasePlayer's life-story counters `LifeStory` doesn't carry (breadth pass, unwired).
//! Hurt/heal totals and the player-kill count are kept inline (`combat::state::set_any_health`,
//! `combat::death`).

use bevy_ecs::prelude::*;

use super::player::Player;

/// `PlayerLifeStory.WeaponStats`.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct WeaponStats {
    pub weapon_name: String,
    pub shots_fired: i32,
    pub shots_hit: i32,
}

/// `lifeStory.killedScientists` / `killedAnimals` / `weaponStats`.
// TODO(exact): fold into LifeStory (and its save) so a new life clears them.
#[derive(Component, Debug, Clone, Default)]
pub struct LifeStoryExtra {
    pub killed_scientists: i32,
    pub killed_animals: i32,
    pub weapon_stats: Option<Vec<WeaponStats>>,
}

fn has_life_story(world: &World, player: Entity) -> bool {
    world.get::<Player>(player).is_some_and(|p| p.life_story.is_some())
}

fn extra(world: &mut World, player: Entity) -> Mut<'_, LifeStoryExtra> {
    let mut e = world.entity_mut(player);
    e.insert_if_new(LifeStoryExtra::default());
    e.into_mut::<LifeStoryExtra>().unwrap_or_else(|| unreachable!("inserted if new"))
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
    if !has_life_story(world, player) {
        return;
    }
    if is(world, killed, "ScientistNPC") || is(world, killed, "ScientistNPC2") {
        extra(world, player).killed_scientists += 1;
    } else if world.get::<Player>(killed).is_some() || is(world, killed, "BasePlayer") {
        if let Some(mut p) = world.get_mut::<Player>(player)
            && let Some(s) = p.life_story.as_mut()
        {
            s.killed_players += 1;
        }
    } else if is(world, killed, "BaseAnimalNPC") || is(world, killed, "SnakeHazard") || is_animal_npc2(world, killed) {
        extra(world, player).killed_animals += 1;
    }
}

/// `killed is BaseNPC2 { IsAnimal: true }`.
fn is_animal_npc2(world: &World, e: Entity) -> bool {
    // TODO(exact): needs BaseNPC2.IsAnimal; every BaseNPC2 ours spawns is an animal.
    is(world, e, "BaseNPC2")
}

fn weapon_stat(world: &mut World, player: Entity, weapon_name: String, f: impl FnOnce(&mut WeaponStats)) {
    let mut x = extra(world, player);
    let stats = x.weapon_stats.get_or_insert_with(Vec::new);
    if let Some(s) = stats.iter_mut().find(|s| s.weapon_name == weapon_name) {
        return f(s);
    }
    let mut s = WeaponStats { weapon_name, ..Default::default() };
    f(&mut s);
    stats.push(s);
}

fn short_prefab_name(world: &World, e: Entity) -> String {
    world.get::<super::Networkable>(e).map_or_else(String::new, |n| crate::combat::attacker_info::short_prefab_name(world, n.prefab_id))
}

/// port: BasePlayer.LifeStoryShotFired
#[crate::probe::hit]
pub fn life_story_shot_fired(world: &mut World, player: Entity, with_weapon: Entity) {
    if !has_life_story(world, player) {
        return;
    }
    let name = short_prefab_name(world, with_weapon);
    weapon_stat(world, player, name, |s| s.shots_fired += 1);
}

/// port: BasePlayer.LifeStoryShotHit
#[crate::probe::hit]
pub fn life_story_shot_hit(world: &mut World, player: Entity, with_weapon: Option<Entity>) {
    let Some(w) = with_weapon.filter(|_| has_life_story(world, player)) else { return };
    let name = short_prefab_name(world, w);
    weapon_stat(world, player, name, |s| s.shots_hit += 1);
}

/// port: BasePlayer.LifeStoryStart — a fresh life story born now; the presence state goes out again.
#[crate::probe::hit]
pub fn life_story_start(world: &mut World, player: Entity) {
    // TODO(exact): `timeBorn = Epoch.Current` and `wipeId = SaveRestore.WipeId`; sim seconds stand in.
    let born = world.resource::<crate::sim::SimTime>().seconds();
    world.entity_mut(player).insert(LifeStoryExtra::default());
    if let Some(mut p) = world.get_mut::<Player>(player) {
        p.life_story = Some(super::life_story::LifeStory { born, sent_category: None, ..Default::default() });
    }
}

/// port: BasePlayer.DelayedTeamUpdate — `UpdateTeam(currentTeam)`.
#[crate::probe::hit]
pub fn delayed_team_update(world: &mut World, player: Entity) {
    let team = crate::teams::current_team(world, player);
    crate::teams::update::update_team(world, player, team);
}
