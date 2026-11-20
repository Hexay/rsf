//! `rsf.talk <npc> <player> begin|end|ground|respond <node> <response>` (tools/tap ScenarioTalk):
//! the conversation RPCs' methods run on a scenario player, the RPC guards skipped; `<npc>` is a
//! tag, `#id` or `@<short prefab name>` (the lowest-id NPCTalking of that prefab).

use bevy_ecs::prelude::*;

use super::provider;
use crate::entity::Networkable;
use crate::vector::RpcRead;

type Find = fn(&World, &str) -> Option<Entity>;

fn short_name(world: &World, e: Entity) -> Option<&str> {
    let path = &crate::deployable::ctx::prefab(world, e)?.path;
    let file = path.rsplit('/').next()?;
    Some(file.strip_suffix(".prefab").unwrap_or(file))
}

fn npc(world: &mut World, tag: &str, find: Find) -> Option<Entity> {
    let Some(name) = tag.strip_prefix('@') else { return find(world, tag) };
    let mut q = world.query::<(Entity, &Networkable)>();
    let all: Vec<(u64, Entity)> = q.iter(world).map(|(e, n)| (n.id.0, e)).collect();
    all.into_iter().filter(|&(_, e)| provider::is_talking(world, e) && short_name(world, e) == Some(name)).min().map(|(_, e)| e)
}

/// The step's reply, `None` when `args` isn't `rsf.talk`.
pub fn talk(world: &mut World, args: &[String], find: Find) -> Option<String> {
    let a = |i: usize| args.get(i).map_or("", String::as_str);
    if a(0) != "rsf.talk" {
        return None;
    }
    let (Some(n), Some(p)) = (npc(world, a(1), find), find(world, a(2))) else { return Some("rsf.talk: no npc/player".into()) };
    let what = a(3);
    if what == "ground" {
        let Some(mut player) = world.get_mut::<crate::entity::player::Player>(p) else { return Some("rsf.talk: not a player".into()) };
        player.model_state.flags |= crate::entity::player::model_flags::ON_GROUND;
        return Some("rsf.talk ground".into());
    }
    let mut body = vec![0u8; 24];
    if what == "respond" {
        body[0..4].copy_from_slice(&a(4).parse::<i32>().unwrap_or(0).to_le_bytes());
        body[4..8].copy_from_slice(&a(5).parse::<i32>().unwrap_or(0).to_le_bytes());
    }
    match what {
        "begin" => super::server_begin_talking(world, n, p, RpcRead(body)),
        "end" => super::on_conversation_ended(world, n, p),
        "respond" => {
            if super::response_pressed(world, n, p, RpcRead(body)).is_err() {
                return Some("rsf.talk respond: threw".into());
            }
        }
        _ => return Some("rsf.talk: begin|end|ground|respond".into()),
    }
    let busy = crate::deployable::ctx::has(world, n, crate::base::flags::RESERVED1);
    Some(format!("rsf.talk {what} -> {}", if busy { "True" } else { "False" }))
}
