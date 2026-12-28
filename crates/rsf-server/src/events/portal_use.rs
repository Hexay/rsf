//! `BasePortal.RPC_UsePortal`: a player walks through a portal (bunker doors, the event dungeons).

use bevy_ecs::prelude::*;
use rsf_physics::{Vec3, v3};

use super::halloween_dungeon_port::{self as dungeon, DungeonConVars, HalloweenDungeonState};
use super::portal::{self, PortalLink};
use crate::deployable::ctx::{self, Args, Rpc};
use crate::entity::rpc_server::RpcError;
use crate::math::unity::transform::{self, Local};
use crate::vehicle::ballista::pose::entity_chain;

/// `GameTip.Styles.Blue_Normal`
const BLUE_NORMAL: i32 = 0;
const UP: Vec3 = v3(0.0, 1.0, 0.0);

/// port: BasePortal.RPC_UsePortal
#[crate::probe::hit]
pub fn rpc_use_portal(world: &mut World, rpc: &Rpc) -> Result<(), RpcError> {
    if crate::base::door::can_interact(world, rpc.player, false) {
        if ctx::is(world, rpc.target, "HalloweenDungeon") {
            use_dungeon_portal(world, rpc.target, rpc.player);
        } else {
            use_portal(world, rpc.target, rpc.player);
        }
    }
    Ok(())
}

/// `HalloweenDungeon.UsePortal` (`halloween_dungeon_port::use_portal`) on the entity's record.
/// TODO(exact): `secondsUsed` stands still after the first entry until HalloweenDungeon.Update runs live.
fn use_dungeon_portal(world: &mut World, e: Entity, player: Entity) {
    let mut s = HalloweenDungeonState { seconds_used: portal::seconds_used(world, e), ..Default::default() };
    let cv = DungeonConVars { lifetime: lifetime(world, e), ..Default::default() };
    let mounted = crate::entity::player_flags::is_mounted(world, player);
    let refusal = match dungeon::use_portal(&mut s, &cv, mounted) {
        dungeon::UsePortal::Collapsing => "collapsePhrase",
        dungeon::UsePortal::Mounted => "mountPhrase",
        dungeon::UsePortal::Enter => {
            portal::set_io(world, e, |io| io.generic_float1 = s.seconds_used);
            return use_portal(world, e, player);
        }
    };
    // TODO(exact): the phrase's token (truth holds its English text only)
    let text = path(world, e, refusal);
    crate::base::toast(world, player, BLUE_NORMAL, ("", &text));
}

/// `GetLifetime`: `halloweendungeon.lifetime`, XmasDungeon's `xmasdungeon.xmaslifetime`.
fn lifetime(world: &World, e: Entity) -> f32 {
    let (var, default) = if ctx::is(world, e, "XmasDungeon") {
        ("xmasdungeon.xmaslifetime", XMAS_LIFETIME)
    } else {
        ("halloweendungeon.lifetime", DungeonConVars::default().lifetime)
    };
    crate::conn::convars::float(world, var, default)
}
const XMAS_LIFETIME: f32 = 1200.0;

/// A string field of the portal's prefab, empty when null.
fn path(world: &World, e: Entity, field: &str) -> String {
    ctx::prefab(world, e).and_then(|p| p.io.as_ref()?.get(field)?.as_str()).unwrap_or_default().to_owned()
}

/// The transform chain of the child Transform `e`'s prefab references in `field`.
fn child(world: &World, e: Entity, field: &str) -> Option<Vec<Local>> {
    let id = world.get::<crate::entity::Networkable>(e)?.prefab_id;
    let p = world.resource::<crate::truth::Prefabs>().field_poses.get(id, field)?;
    let mut chain = entity_chain(world, e).to_vec();
    chain.push(Local { position: p.position, rotation: p.rotation, scale: p.lossy_scale });
    Some(chain)
}

/// port: BasePortal.UsePortal
#[crate::probe::hit]
pub fn use_portal(world: &mut World, e: Entity, player: Entity) {
    let mut link: PortalLink = portal::stored(world, e);
    portal::link_portal(world, e, &mut link);
    let Some(target) = link.target_portal else { return };
    let (Some(entry), Some(anchor)) = (child(world, target, "localEntryExitPos"), child(world, target, "relativeAnchor")) else { return };
    if let Some(mut ah) = world.get_mut::<crate::entity::antihack::AntiHack>(player) {
        ah.state.pause_flyhack(1.0);
        ah.state.pause_speedhack(1.0);
    }
    crate::entity::player_stall::apply_stall_protection(world, player, 4.0);
    let from = crate::entity::bounds::world_frame(world, player).0;
    let here = entity_chain(world, e).to_vec();
    let mirrored = ctx::prefab(world, e).and_then(|p| p.io.as_ref()?.get("isMirrored")?.as_bool()).unwrap_or(true);
    let (to, view) = if mirrored {
        let facing = transform::inverse_transform_direction(&here, crate::combat::player::body_forward(world, player));
        let local = transform::inverse_transform_point(&here, from);
        (transform::transform_point(&anchor, local), transform::transform_direction(&anchor, facing))
    } else {
        (transform::world_position(&entry), transform::world_rotation(&entry).rotate(v3(0.0, 0.0, 1.0)))
    };
    let (gone, come, sound) = (path(world, e, "disappearEffect"), path(world, e, "appearEffect"), path(world, e, "transitionSoundEffect"));
    crate::combat::effects::run_at(world, &gone, from, UP, 0);
    crate::combat::effects::run_at(world, &come, to, UP, 0);
    ctx::rpc_player(world, player, player, "StartLoading_Quick", Args::new().bool(true));
    crate::children::parenting::set_parent(world, player, None, 0, true, false);
    crate::entity::antihack::teleport(world, player, to.into());
    ctx::rpc_player(world, player, player, "ForceViewAnglesTo", Args(crate::entity::rpc::vector_arg(view.into())));
    crate::combat::effects::run_at(world, &sound, transform::world_position(&anchor), UP, 0);
    crate::entity::player::update_network_group(world, player);
    crate::entity::sash::set_player_flag(world, player, crate::entity::player_flags::pf::RECEIVING_SNAPSHOT, true);
    ctx::update_now(world, e);
}
