//! The player parts of the `Save` chain (`entity::save`).

use bevy_ecs::prelude::*;
use rsf_proto::generated::global::{ItemId, ModelState, NetworkableId};
use rsf_proto::generated::protobuf::{
    BaseCombat, BasePlayer, Entity as ProtoEntity, Missions, PlayerMetabolism, PlayerModifiers,
};

use super::inventory::PlayerInventory;
use super::player::{Player, flags, model_flags};
use super::save::SaveInfo;
use crate::truth::gestures::Animation;

/// `BaseCombatEntity.Save` → `BasePlayer.Save` and the parts that hang off a player.
pub(super) fn save_player(world: &World, e: Entity, p: &Player, info: SaveInfo, msg: &mut ProtoEntity) {
    if !info.for_disk && let Some(b) = msg.base_entity.as_deref_mut() {
        let pinned = world.get::<super::player_pins::PreWindowView>(e).map(|v| v.0);
        b.rot = pinned.unwrap_or_else(|| p.network_rotation()).proto();
    }
    // port: BaseEntity.Save's `localPosition` and `ParentInfo`; the disk form keeps the world
    // pose (our loader does not re-parent players).
    // a `Parent` seat's rider: the seat's child at its origin (`vehicle::mount::rider_pose`)
    let parent = p.parent.map(|par| (par.uid, crate::math::Vec3::from(par.local)))
        .or_else(|| crate::vehicle::mount::rider_pose::network_parent(world, e));
    if !info.for_disk && let Some((uid, local)) = parent {
        if let Some(b) = msg.base_entity.as_deref_mut() {
            b.pos = local.proto();
        }
        msg.parent = Some(Box::new(rsf_proto::generated::protobuf::ParentInfo {
            uid: NetworkableId(uid),
            bone: 0,
        }));
    }
    save_base_combat(p, msg);
    let viewer_admin = !info.for_disk
        && world
            .get_resource::<super::groups::SubscriberIndex>()
            .and_then(|s| s.0.get(&info.for_connection))
            .and_then(|&v| world.get::<Player>(v))
            .is_some_and(|v| v.has(flags::IS_ADMIN));
    let mounted = world.get::<crate::vehicle::Mounted>(e).is_some();
    save_base_player(p, world.get::<PlayerInventory>(e), (info, info.game_time(world)), viewer_admin, mounted, msg);
    let unredacted = info.for_disk || viewer_admin || p.owner == Some(info.for_connection);
    if let Some(bp) = msg.base_player.as_deref_mut() {
        bp.current_team = crate::teams::saved_current_team(world, p.userid, unredacted);
        if !info.for_disk && let Some(g) = p.gesture.current.as_ref().filter(|g| g.animation == Animation::Loop) {
            bp.looping_gesture = g.id;
        }
        save_persisted(world, e, p, info, bp);
    }
    crate::clans::save(world, e, info, msg);
    if let Some(bp) = msg.base_player.as_mut()
        && bp.metabolism.is_some()
    {
        bp.metabolism = Some(Box::new(crate::combat::metabolism::save(world, e)));
    }
    if let Some(bp) = msg.base_player.as_mut()
        && bp.modifiers.is_some()
    {
        bp.modifiers = Some(Box::new(crate::modifiers::save(world, e, info.for_disk)));
    }
}

/// port: BasePlayer.Save — `reputation` (BasePlayer.Load's, then UpdateReputations'); the owner's
/// `persistantData`, `cachedPersistantPlayer` from PlayerInit's `GetPlayerInfo`: an empty
/// PersistantPlayer, as for a user with no blueprints row; the owner's cached `missions` from
/// before the window when pinned (`player_pins`).
/// TODO(exact): a real user's unlocked blueprints (the blueprints DB is not captured).
#[crate::probe::hit(host = true)]
fn save_persisted(world: &World, e: Entity, p: &Player, info: SaveInfo, bp: &mut BasePlayer) {
    bp.reputation = world.get::<crate::notify::relationship_port::Reputation>(e).map_or(0, |r| r.value);
    bp.shelter_count = crate::deployable::small::legacy_shelter::count(world, p.userid);
    if !info.for_disk && p.owner == Some(info.for_connection) {
        bp.persistant_data = Some(Box::default());
        if let Some(m) = super::player_pins::cached_missions(world, p.userid) {
            bp.missions = Some(Box::new(m));
        }
    }
}

/// port: BaseCombatEntity.Save
#[crate::probe::hit(host = true)]
fn save_base_combat(p: &Player, msg: &mut ProtoEntity) {
    msg.base_combat = Some(Box::new(BaseCombat {
        state: p.lifestate,
        health: p.health,
        ..Default::default()
    }));
}

/// port: BasePlayer.Save — owner (`net.connection == info.forConnection`) gets metabolism,
/// modifiers, the main container and the cached missions; everyone else gets the flag/health
/// redactions (an admin viewer still sees health and the spectating flag). `heldEntity` is
/// `svActiveItemID`.
#[crate::probe::hit(host = true)]
fn save_base_player(
    p: &Player,
    inv: Option<&PlayerInventory>,
    (info, time): (SaveInfo, f32),
    viewer_admin: bool,
    mounted: bool,
    msg: &mut ProtoEntity,
) {
    let owner = p.owner == Some(info.for_connection);
    let mut bp = BasePlayer {
        userid: p.userid,
        name: Some(p.name.clone()),
        player_flags: p.flags,
        // Not admin/developer: the skin overrides are -1 (BasePlayer.Save).
        skin_col: -1.0,
        skin_tex: -1.0,
        skin_mesh: -1.0,
        model_state: Some(Box::new({
            let mut ms = p.model_state.clone();
            update_model_state(&mut ms, p.flags, p.lifestate == super::player::life::DEAD, mounted);
            ms
        })),
        inventory: inv.map(|i| Box::new(i.save(info.for_disk || owner))),
        held_entity: ItemId(inv.map_or(0, |i| i.active_item)),
        // `mortarCooldown.LeftFrom(time)` of a never-set cooldown: minus the snapshot time.
        mortar_cooldown: -time,
        // Gotcha: set only for disk, but pooled protos reset strings to "" (ResetToPool), so the
        // wire always carries an empty respawnId (out/tap/25675327, every player snapshot).
        respawn_id: Some(String::new()),
        paintball_color: p.paintball_color,
        ..Default::default()
    };
    if owner {
        bp.metabolism = Some(Box::new(save_metabolism(p)));
        bp.modifiers = Some(Box::new(PlayerModifiers::default()));
        // A wiped `PlayerState.missions` (EnterGame): no active mission.
        bp.missions = p.missions.then(|| {
            Box::new(Missions {
                active_mission: -1,
                ..Default::default()
            })
        });
    } else {
        bp.player_flags &= !(flags::IS_ADMIN | flags::IS_DEVELOPER);
        if let Some(c) = msg.base_combat.as_mut().filter(|_| !viewer_admin) {
            c.health = 100.0;
            bp.player_flags &= !flags::SPECTATING;
        }
    }
    msg.base_player = Some(Box::new(bp));
}

/// port: BasePlayer.UpdateModelState — alive and not spectating: the flag-backed bits follow
/// `flags` (a player's, or a player-type NPC's record: `npc::save`), `mounted` is `isMounted`.
/// TODO(exact): `isInvisible` isn't modelled.
#[crate::probe::hit]
pub fn update_model_state(ms: &mut ModelState, flags: i32, dead: bool, mounted: bool) {
    use super::player_flags::pf;
    if dead || flags & pf::SPECTATING == pf::SPECTATING {
        return;
    }
    let has = |f: i32| flags & f == f;
    for (bit, on) in [
        (model_flags::SLEEPING, has(pf::SLEEPING)),
        (model_flags::MOUNTED, mounted),
        (model_flags::RAGDOLLING, has(pf::RAGDOLLING)),
        (model_flags::RELAXED, has(pf::RELAXED)),
        (model_flags::CRAWLING, has(pf::WOUNDED) && !has(pf::INCAPACITATED)),
        (model_flags::LOADING, has(pf::LOADING_AFTER_TRANSFER)),
    ] {
        if on {
            ms.flags |= bit;
        } else {
            ms.flags &= !bit;
        }
    }
}

/// port: PlayerMetabolism.Save — M1 has no metabolism sim: fixed start values.
#[crate::probe::hit]
fn save_metabolism(p: &Player) -> PlayerMetabolism {
    PlayerMetabolism {
        health: p.health,
        calories: 100.0,
        hydration: 100.0,
        heartrate: 0.5,
        temperature: 20.0,
        oxygen: 1.0,
        ..Default::default()
    }
}
