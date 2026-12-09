//! The hunt's scores, end-of-hunt messages and awards, cleanup and `Save`.

use bevy_ecs::prelude::*;
use rsf_proto::generated::protobuf::{EggHunt, EggHuntEggHunter, Entity as ProtoEntity};

use super::{Hunt, Hunter};
use crate::gather::give::GiveReason;

/// Translate.Phrase english texts: (top, place) per type; reward and no-players are the base's.
const EGG: (&str, &str) = ("{0} is the top bunny with {1} eggs collected.", "You placed {0} of {1} with {2} eggs collected.");
const CANDY: (&str, &str) = ("{0} is the top creep with {1} candies collected.", "You placed {0} of {1} with {2} candies collected.");
const REWARD: &str = "You received {0}x {1} as an award!.";
const NO_PLAYERS: &str = "Wow, no one played so no one won.";

fn fill(template: &str, args: &[String]) -> String {
    args.iter().enumerate().fold(template.to_owned(), |s, (i, a)| s.replace(&format!("{{{i}}}"), a))
}

/// port: EggHuntEvent.IncrementScore
#[crate::probe::hit]
pub(super) fn increment_score(world: &mut World, hunt: Entity, player: Entity) {
    let (userid, name) = world.get::<crate::entity::player::Player>(player).map_or((0, String::new()), |p| (p.userid, p.name.clone()));
    if let Some(mut h) = world.get_mut::<Hunt>(hunt) {
        match h.hunters.iter_mut().find(|x| x.userid == userid) {
            Some(x) => x.eggs += 1,
            None => h.hunters.push(Hunter { userid, name, eggs: 1 }),
        }
    }
    super::queue_update(world, hunt);
}

/// port: EggHuntEvent.GetTopHunters — most eggs first. Gotcha: `List.Sort` is an insertion sort
/// (stable) up to 16 hunters only; past that vanilla's introsort may order ties differently.
#[crate::probe::hit]
fn top_hunters(world: &World, hunt: Entity) -> Vec<Hunter> {
    let mut v = world.get::<Hunt>(hunt).map_or(Vec::new(), |h| h.hunters.clone());
    v.sort_by_key(|h| std::cmp::Reverse(h.eggs));
    v
}

/// port: EggHuntEvent.PrintWinnersAndAward — the top hunter broadcast, each found hunter's
/// place, then `placementAwards[i]` to the i-th (PickedUp) with its message.
#[crate::probe::hit]
pub(super) fn print_winners_and_award(world: &mut World, hunt: Entity) {
    let (top, place) = if crate::events::is(world, hunt, "HalloweenHunt") { CANDY } else { EGG };
    let hunters = top_hunters(world, hunt);
    let Some(first) = hunters.first() else {
        crate::conn::chat::broadcast(world, NO_PLAYERS, "", "#eee");
        return;
    };
    crate::conn::chat::broadcast(world, &fill(top, &[first.name.clone(), first.eggs.to_string()]), "", "#eee");
    let count = hunters.len().to_string();
    for (i, h) in hunters.iter().enumerate() {
        match crate::admin::find_by_id(world, h.userid) {
            Some(p) => crate::conn::chat::chat_add(world, p, fill(place, &[(i + 1).to_string(), count.clone(), h.eggs.to_string()])),
            None => tracing::warn!("EggHuntEvent PrintWinnersAndAward could not find player with id :{}", h.userid),
        }
    }
    let awards = world.get::<Hunt>(hunt).map_or(Vec::new(), |h| h.awards.clone());
    for ((short, amount), h) in awards.iter().zip(&hunters) {
        let Some(p) = crate::admin::find_by_id(world, h.userid) else { continue };
        let def = world.resource::<crate::truth::ItemDefinitions>().by_name(short).map(|d| (d.itemid, d.display_name.clone()));
        let Some((id, display)) = def else { continue };
        if let Some(item) = crate::gather::give::create(world, id, crate::math::cast::f32_i32(*amount)) {
            crate::gather::give::give_item(world, p, item, GiveReason::PickedUp);
        }
        crate::conn::chat::chat_add(world, p, fill(REWARD, &[crate::math::cast::f32_i32(*amount).to_string(), display]));
    }
}

/// port: EggHuntEvent.CleanupEggs
#[crate::probe::hit]
pub(super) fn cleanup_eggs(world: &mut World, hunt: Entity) {
    let eggs: Vec<Entity> = world.get::<Hunt>(hunt).map_or(Vec::new(), |h| h.spawned.iter().flat_map(|(_, l)| l.clone()).collect());
    for g in eggs {
        if world.get_entity(g).is_ok() {
            crate::entity::kill::kill(world, g);
        }
    }
}

/// port: EggHuntEvent.Save — the top 10 hunters.
#[crate::probe::hit]
pub fn save(world: &World, e: Entity, msg: &mut ProtoEntity) {
    if world.get::<Hunt>(e).is_none() {
        return;
    }
    let hunters = top_hunters(world, e)
        .into_iter()
        .take(10)
        .map(|h| EggHuntEggHunter { display_name: Some(h.name), num_eggs: h.eggs, player_id: h.userid })
        .collect();
    msg.egg_hunt = Some(Box::new(EggHunt { hunters }));
}
