//! Harvest: pick (and eat) fruit, take clones, clear dying plants. Items leave as [`Effect`]s
//! (the host's ItemManager); `player: None` = dropped at the plant.

use crate::curve::evaluate;
use crate::genes::YIELD;
use crate::growth::{change_state, die, reset_season, tell_planter};
use crate::math::{round_to_int, w};
use crate::model::{Effect, Env, Farm};
use crate::props::{DYING, MATURE};
use crate::trace::{flag, traced};

fn player_arg(player: Option<u64>) -> serde_json::Value {
    player.map_or(serde_json::Value::Null, serde_json::Value::from)
}

/// port: GrowableEntity.CanPick — the deep-sea toll (static planters there) is the host's check.
#[rsf_port::track]
pub fn can_pick(fm: &Farm, id: u64) -> bool {
    fm.stage(id).resources > 0.0
}

/// port: GrowableEntity.CanClone
#[rsf_port::track]
pub fn can_clone(fm: &Farm, id: u64) -> bool {
    fm.stage(id).resources > 0.0 && fm.props(id).clone_item.is_some()
}

/// port: GrowableEntity.CurrentPickAmount
#[rsf_port::track]
pub fn current_pick_amount(fm: &Farm, id: u64) -> i32 {
    let amount = ((w(fm.stage(id).resources) + w(fm.g(id).yield_)) * f64::from(fm.props(id).pickup_multiplier)) as f32;
    round_to_int(amount)
}

/// port: GrowableEntity.PickFruit
#[rsf_port::track]
pub fn pick_fruit(fm: &mut Farm, env: &mut dyn Env, id: u64, player: Option<u64>, eat: bool) {
    traced(fm, env, "GrowableEntity.PickFruit", Some(id), || vec![("player", player_arg(player)), ("eat", flag(eat))], |fm, env| {
        if !can_pick(fm, id) {
            return;
        }
        fm.gm(id).harvests += 1;
        give_fruit(fm, env, id, player, current_pick_amount(fm, id), eat);
        distribute_items(fm, env, id, player);
        reset_season(fm, env, id);
        pick_effect(fm, id);
        let props = fm.props(id);
        if fm.g(id).harvests >= props.max_harvests {
            if props.disappear_after_harvest {
                tell_planter(fm, env, id);
                die(fm, env, id);
            } else {
                change_state(fm, env, id, DYING, true, false);
            }
        } else {
            change_state(fm, env, id, MATURE, true, false);
        }
    })
}

fn pick_effect(fm: &mut Farm, id: u64) {
    if let Some(path) = fm.props(id).pick_effect.clone() {
        let pos = fm.g(id).pos;
        fm.effects.push(Effect::Fx { path, pos });
    }
}

/// port: GrowableEntity.GiveFruit — one item per unit when the fruit has a condition (scaled by
/// `fruitVisualScaleCurve` over the stage's progress). `RandomItemDispenser` is the host's.
#[rsf_port::track]
fn give_fruit(fm: &mut Farm, env: &mut dyn Env, id: u64, player: Option<u64>, amount: i32, eat: bool) {
    if amount <= 0 {
        return;
    }
    let Some(item) = fm.props(id).pickup_item.clone() else { return };
    let condition = fm.condition_items.contains(&item);
    let progress = fm.g(id).stage_age / fm.stage(id).life_length_seconds();
    let scale = condition.then(|| evaluate(&fm.props(id).fruit_visual_scale_curve, progress));
    let (n, each) = if condition { (amount, 1) } else { (1, amount) };
    for _ in 0..n {
        match player {
            Some(p) if eat => fm.effects.push(Effect::Eat { from: id, player: p, item: item.clone(), amount: each }),
            _ => give(fm, env, Effect::Give { from: id, player, item: item.clone(), amount: each, genes: None, condition: scale }),
        }
    }
}

/// port: RandomItemDispenser.DistributeItems — each chance in order on the global Random
/// (`TryAward`: won when `Chance >= Range(0, 1)`), stopping at the first win when `OnlyAwardOne`;
/// no tutorial players, so `IgnoreInTutorial` never skips.
#[rsf_port::track]
fn distribute_items(fm: &mut Farm, env: &mut dyn Env, id: u64, player: Option<u64>) {
    let Some(d) = fm.plants.dispensers.get(&fm.g(id).prefab).cloned() else { return };
    for (item, amount, chance) in d.chances {
        if chance < fm.draws().range("RandomItemDispenser.TryAward", 0.0, 1.0) {
            continue;
        }
        give(fm, env, Effect::Give { from: id, player, item, amount, genes: None, condition: None });
        if d.only_award_one {
            break;
        }
    }
}

/// An [`Effect::Give`]; with no receiver it is an `Item.Drop` here and now ([`Env::dropped`]).
fn give(fm: &mut Farm, env: &mut dyn Env, e: Effect) {
    let drop = matches!(e, Effect::Give { player: None, .. });
    fm.effects.push(e);
    if drop {
        env.dropped(&mut fm.rng, fm.trace.as_mut());
    }
}

/// port: GrowableEntity.TakeClones
#[rsf_port::track]
pub fn take_clones(fm: &mut Farm, env: &mut dyn Env, id: u64, player: u64) {
    if !can_clone(fm, id) {
        return;
    }
    let n = fm.props(id).base_clone_count + fm.g(id).genes.count(YIELD) / 2;
    if n <= 0 {
        return;
    }
    let Some(item) = fm.props(id).clone_item.clone() else { return };
    let genes = fm.g(id).genes.encode();
    fm.effects.push(Effect::Give { from: id, player: Some(player), item, amount: n, genes: Some(genes), condition: None });
    pick_effect(fm, id);
    tell_planter(fm, env, id);
    die(fm, env, id);
}

/// port: GrowableEntity.RemoveDying
#[rsf_port::track]
pub fn remove_dying(fm: &mut Farm, env: &mut dyn Env, id: u64, receiver: Option<u64>) {
    traced(fm, env, "GrowableEntity.RemoveDying", Some(id), || vec![("receiver", player_arg(receiver))], |fm, env| {
        let Some(item) = fm.props(id).remove_dying_item.clone().filter(|_| fm.g(id).state == DYING) else { return };
        remove_dying_effect(fm, id);
        give(fm, env, Effect::Give { from: id, player: receiver, item, amount: 1, genes: None, condition: None });
        tell_planter(fm, env, id);
        die(fm, env, id);
    })
}

fn remove_dying_effect(fm: &mut Farm, id: u64) {
    if let Some(path) = fm.props(id).remove_dying_effect.clone() {
        let pos = fm.g(id).pos;
        fm.effects.push(Effect::Fx { path, pos });
    }
}

/// port: GrowableEntity.ForceRemove
#[rsf_port::track]
pub fn force_remove(fm: &mut Farm, env: &mut dyn Env, id: u64) {
    if fm.props(id).remove_dying_item.is_none() {
        return;
    }
    remove_dying_effect(fm, id);
    tell_planter(fm, env, id);
    die(fm, env, id);
}

/// The other growables under this one's parent, in `children` order (the `*All` RPCs).
pub fn siblings(fm: &Farm, id: u64) -> Vec<u64> {
    let Some(p) = fm.g(id).parent.and_then(|p| fm.planters.get(&p)) else { return Vec::new() };
    p.children.iter().copied().filter(|c| *c != id && fm.growables.contains_key(c)).collect()
}
