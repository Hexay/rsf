//! Mutated actions from states the random loop leaves at once: dead, wounded, seated. The state is
//! set up (`kill`, admin `injure`, a seat nearby or an admin-spawned chair), 2–4 actions run in it
//! (each logged with its own seed), then it is left (respawn, admin `recover`, dismount).

use serde_json::json;
use tracing::warn;

use super::super::agent::Bot;
use super::super::precond;
use super::super::rng::Rng;
use super::super::view::Near;
use crate::error::Result;

const CHAIR: &str = "chair.deployed";
const MOUNTABLE: &str = "BaseMountable";

#[derive(Debug, Clone, Copy)]
enum State {
    Dead,
    Wounded,
    Mounted(u64),
}

pub async fn run(bot: &mut Bot, r: &mut Rng, seed: u64) -> Result<()> {
    let Some(state) = (match r.below(3) {
        0 => enter_console(bot, seed, "dead", "global.kill").await?.then_some(State::Dead),
        1 => enter_console(bot, seed, "wounded", "global.injure").await?.then_some(State::Wounded),
        _ => seat(bot, seed).await?.map(State::Mounted),
    }) else {
        return Ok(());
    };
    for _ in 0..2 + r.below(3) {
        if !bot.connected() {
            return Ok(());
        }
        let s = r.next_u64();
        let mut sub = Rng::for_bot(s, 0);
        let res = match r.below(4) {
            0 | 1 => super::rpc::run(bot, &mut sub, s).await,
            2 => super::wire::item(bot, &mut sub, s).await,
            _ => super::console::run(bot, &mut sub, s).await,
        };
        if let Err(e) = res {
            warn!(bot = bot.idx, ?state, seed = s, "mutate in state: {e}");
        }
    }
    if !bot.connected() {
        return Ok(());
    }
    match state {
        State::Dead => super::super::scenario::respawn_at_rally(bot).await,
        State::Wounded => {
            bot.intent("setup", "global.recover", json!(null), 0, 800, |c| c.console("global.recover")).await.map(drop)
        }
        State::Mounted(s) => precond::dismount_from(bot, s).await,
    }
}

/// Runs `line`, logged as the state action; whether the bot is in the state after it.
async fn enter_console(bot: &mut Bot, seed: u64, state: &str, line: &str) -> Result<bool> {
    let label = format!("state:{state}");
    super::send(bot, (seed, &label), line, json!({}), 0, |c| c.console(line)).await?;
    bot.idle(300).await?;
    let v = bot.view();
    Ok(match state {
        "dead" => v.dead,
        _ => v.wounded(),
    })
}

/// A mountable within 15 m, else an admin-spawned chair; mounted, its id.
async fn seat(bot: &mut Bot, seed: u64) -> Result<Option<u64>> {
    let v = bot.view();
    let truth = &bot.sh.truth;
    let near: Option<Near> = v
        .near
        .iter()
        .find(|n| n.dist < 15.0 && n.parent == 0 && n.player.is_none() && truth.is(n.prefab, MOUNTABLE))
        .cloned();
    let chair = match near {
        Some(n) => Some(n),
        None => {
            let Some(prefab) = truth.prefabs.iter().find(|(_, p)| p.short == CHAIR).map(|(id, _)| *id) else {
                return Ok(None);
            };
            let at = bot.ground_ahead(2.0);
            bot.spawn_entity(prefab, &at).await?
        }
    };
    let Some(chair) = chair else { return Ok(None) };
    let seated = precond::mount(bot, &chair).await?;
    let detail = json!({"seat": chair.id, "mounted": seated.is_some()});
    bot.note("mutate", "state:mounted", json!({"seed": seed, "mut": "state:mounted", "detail": detail}), &Default::default());
    Ok(seated)
}
