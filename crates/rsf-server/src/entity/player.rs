//! The player entity: `BasePlayer.PlayerInit`, sleeping and disconnect. Spawning is in `respawn`.

use bevy_ecs::prelude::*;
use rsf_net::TickStream;
use rsf_proto::generated::global::ModelState;

use super::groups::{Subscriber, SubscriberIndex, on_subscription_change, switch_group};
use super::life_story::LifeStory;
use super::save::send_snapshot;
use super::visibility::{LIMBO_GROUP, NetworkRange, VisibilityGrid};
use super::{NetworkDirty, Networkable, Transform, global, kill, loading};
use crate::math::Vec3;
use crate::net::ConnId;
use crate::world::WorldInfo;

/// `StringPool.Get("assets/prefabs/player/player.prefab")`.
pub const PLAYER_PREFAB: u32 = 4_108_440_852;

pub use super::player_consts::{buttons, flags, life, model_flags};

/// Who the connection says it is, after auth, and what its ClientReady asked for.
#[derive(Debug, Clone)]
pub struct PlayerIdentity {
    pub userid: u64,
    pub name: String,
    pub auth_level: u32,
    pub global_networking: bool,
}

#[derive(Component, Debug)]
#[component(on_insert = crate::children::links::on_link::<Player>, on_remove = crate::children::links::on_unlink::<Player>)]
pub struct Player {
    pub userid: u64,
    pub name: String,
    /// `_name`: BasePlayer.ToString's text, fixed by its first call (a rename keeps it).
    pub to_string_cache: Option<String>,
    pub flags: i32,
    pub lifestate: i32,
    pub health: f32,
    /// `viewAngles`, degrees, as the tick's `aimAngles` carried them (not wrapped).
    pub view_angles: Vec3,
    /// `tickViewAngles`: the last tick's, `view_angles` once finalized (`body_facing::finalize_view`).
    pub tick_view_angles: Vec3,
    /// `transform.rotation` yaw, degrees: the spawn point's, identity once ticks set view
    /// angles (BasePlayer.cs:15989-15995).
    pub transform_yaw: f32,
    /// `transform.rotation` a parent left it with or its save held, in place of the yaw (`crate::parent::rotation`).
    pub turned: Option<rsf_physics::Quat>,
    /// `eyes.bodyRotation` (`super::body_facing`).
    pub body_rotation: rsf_physics::Quat,
    /// `eyes.viewOffset`, as the last `NetworkUpdate` left it (`super::player_eyes`).
    pub view_offset: rsf_physics::Vec3,
    pub model_state: ModelState,
    pub model: super::player_model::ModelSync,
    pub owner: Option<ConnId>,
    /// `lastReceivedTick` and its decoder.
    pub ticks: TickStream,
    /// `lastTickTime` in sim seconds; `None` until the first Tick.
    pub last_tick_time: Option<f32>,
    /// `lastStallTime`, 0 before any (`super::player_stall`).
    pub last_stall_time: f32,
    /// `stallProtectionTime`: seconds left in which the player can't count as stalled.
    pub stall_protection_time: f32,
    /// `desyncTimeRaw`: cached once a frame by `admission::gather_players_to_update`, so an RPC
    /// read sees the previous frame's (a Tick earlier in this frame does not lower it).
    pub desync_time_raw: f32,
    /// `serverInput` current and previous buttons (`InputState.Flip`).
    pub buttons: (i32, i32),
    /// `serverInput.current.mouseDelta`.
    pub mouse_delta: crate::math::Vec3,
    /// `serverInput.current.aimAngles`.
    pub aim_angles: crate::math::Vec3,
    pub missions: super::player_missions::PlayerMissions,
    /// `lifeStory`: set by RespawnAt, `None` while dead.
    pub life_story: Option<LifeStory>,
    /// `parentEntity` set by a `TriggerParent` (`crate::parent`); a seat's rider is `Mounted`.
    pub parent: Option<crate::parent::Parent>,
    pub parent_triggers: crate::parent::trigger::Contacts,
    pub safe_zones: crate::world::safe_zone_trigger::Contacts,
    /// On `SimpleAIMemory.PlayerIgnoreList` (`npc::ignored`).
    pub ai_ignored: bool,
    pub ladders: super::player_triggers::Ladders,
    pub underground: super::underground::Cache,
    pub loot_rads: super::loot_rads::LootRads,
    /// The `ServerFall` invoke while it runs (`super::server_fall`).
    pub fall: Option<super::server_fall::Fall>,
    /// Its `PlayerGrid` cell (`super::player_grid`); `None` = not in the grid.
    pub grid_cell: Option<(i32, i32)>,
    /// `PlayHeavyLandingAnimation` (`vehicle::parachute`).
    pub heavy_landing: bool,
    /// `server_paintballColor` (`guns::paintball`).
    pub paintball_color: i32,
    pub gesture: crate::notify::gesture::Gesture,
    pub noise: crate::combat::health_port::Noise,
}

impl Player {
    pub fn has(&self, flag: i32) -> bool {
        self.flags & flag != 0
    }

    /// port: BasePlayer.SetPlayerFlag
    #[crate::probe::hit]
    pub fn set(&mut self, flag: i32, on: bool) {
        if on {
            self.flags |= flag;
        } else {
            self.flags &= !flag;
        }
    }

    /// port: BasePlayer.GetNetworkRotation — `Quaternion.Euler(viewAngles).eulerAngles`, what
    /// snapshots and `SendNetworkUpdate_Position` carry (`NetworkPositionTick` sends the raw angles).
    #[crate::probe::hit]
    pub fn network_rotation(&self) -> Vec3 {
        use crate::math::unity::{euler, euler_angles};
        euler_angles(euler(self.view_angles.into())).into()
    }

    /// `transform.forward`.
    pub fn transform_forward(&self) -> rsf_physics::Vec3 {
        super::body_facing::yaw_forward(self.transform_yaw)
    }
}

/// port: BasePlayer.IsGod — an admin or developer, connected, whose client info has
/// `global.god` on (ClientReady's info; `Connection.info.GetBool` = `bool.TryParse`: "true" in
/// any case, whitespace trimmed — `ServerSetGod`'s "1" reads false).
#[crate::probe::hit]
pub fn is_god(world: &World, e: Entity) -> bool {
    let Some(p) = world.get::<Player>(e) else { return false };
    if !(super::player_flags::is_admin(world, e) || super::player_flags::is_developer(world, e)) {
        return false;
    }
    if !crate::clans::tracker::is_connected(world, e) {
        return false;
    }
    p.owner
        .and_then(|c| crate::conn::connection(world, c))
        .and_then(|c| c.info.get("global.god"))
        .is_some_and(|v| v.trim().eq_ignore_ascii_case("true"))
}

/// `BaseNetworkable.networkRange` for players.
pub const PLAYER_RANGE: NetworkRange = NetworkRange::Medium;

/// Whether vanilla's `UpdateNetworkGroup` throws at `pos` (`VisibilityGrid::get_id_throws`).
pub fn network_group_throws(world: &World, pos: crate::math::Vec3) -> bool {
    world.get_resource::<VisibilityGrid>().is_some_and(|g| g.get_id_throws(pos))
}

/// port: BaseNetworkable.UpdateNetworkGroup — `net.UpdateGroups(position, networkRange)`, then
/// `GroupChange` to the new group's subscribers when it moved; parented held entities follow
/// silently (BaseEntity.OnNetworkGroupChange → `child.net.SwitchGroup`, no GroupChange).
#[crate::probe::hit]
pub fn update_network_group(world: &mut World, e: Entity) {
    super::network::group_update_ran(world, e);
    let Some(pos) = world.get::<Transform>(e).map(|t| t.position) else {
        return;
    };
    if network_group_throws(world, pos) {
        return;
    }
    let terrain = world.resource::<WorldInfo>().height.height(pos.x, pos.z);
    let group = world
        .resource::<VisibilityGrid>()
        .group_id(pos, terrain, PLAYER_RANGE);
    let was_spawned = world
        .get::<Networkable>(e)
        .is_some_and(|n| n.group.is_some());
    if switch_group(world, e, group) && was_spawned {
        super::network::send_network_group_change(world, e);
        let Some(id) = world.get::<Networkable>(e).map(|n| n.id) else {
            return;
        };
        let mut children = super::held::children_of(world, id);
        children.extend(crate::base::slots::children_of(world, id));
        for child in crate::children::links::in_add_order(world, e, children) {
            super::held_children::switch_group(world, child, group);
        }
    }
}

/// port: BasePlayer.PlayerInit — owner, flags, a dead player to Limbo, subscriber
/// (`net.StartSubscriber`: own group, then the near ring), own snapshot, `net_global`'s
/// snapshot, RPC StartLoading, the admin UI commands, the craft queue (`SendToOwner`);
/// `previousLifeStory` from the user's persistence (`combat::persistence`), the StatSave invoke's
/// draws (the save itself is not ported), the cargo patrol path, `requestingReputationUpdate`.
/// Harmony patches run first (`plugins::route_server`).
#[crate::probe::hit]
pub fn player_init(world: &mut World, e: Entity, conn: ConnId, who: &PlayerIdentity) {
    crate::plugins::route_server::player_init(world, e, who.userid, &who.name, |w| player_init_unrouted(w, e, conn, who));
}

fn player_init_unrouted(world: &mut World, e: Entity, conn: ConnId, who: &PlayerIdentity) {
    let Some(mut p) = world.get_mut::<Player>(e) else {
        return;
    };
    p.set(flags::CONNECTED, true);
    crate::metabolism::offline::run_offline_metabolism(world, e, false);
    let Some(mut p) = world.get_mut::<Player>(e) else { return };
    p.userid = who.userid;
    p.name = who.name.clone();
    p.owner = Some(conn);
    p.last_tick_time = None;
    p.set(flags::RECEIVING_SNAPSHOT, true);
    p.set(flags::IS_ADMIN, who.auth_level != 0);
    let dead = p.lifestate == life::DEAD;
    crate::blueprints::player::load(world, e);
    crate::persist::player_states::load(world, who.userid);
    let initial = crate::rand::unpinned_range(world, "BasePlayer.PlayerInit", 5.0, 10.0);
    let random = crate::rand::unpinned_range(world, "BasePlayer.PlayerInit", 0.0, 6.0);
    super::invoke_handler::invoke_randomized(world, e, "BasePlayer.StatSave", initial, 30.0, random);
    let previous = crate::combat::persistence::last_life_story(world, who.userid);
    crate::combat::state::state(world, e).previous_life = previous;
    if dead && switch_group(world, e, LIMBO_GROUP) {
        super::network::send_network_group_change(world, e);
    }
    super::antihack::reset(world, e);
    world.entity_mut(e).insert(Subscriber::new(conn));
    world.resource_mut::<SubscriberIndex>().0.insert(conn, e);
    on_subscription_change(world, e);
    send_snapshot(world, e, e);
    global::start_sending_snapshot(world, e, who.global_networking);
    loading::start_loading(world, e);
    // Admins hear which UI toggles are on (no creative mode or invisibility here, every
    // antihack protection on: no warnings).
    if who.auth_level != 0 {
        let off = ["False".to_owned()];
        super::rpc::command(world, e, "debug.setcreative_ui", &off);
        super::rpc::command(world, e, "debug.setinvis_ui", &off);
    }
    crate::craft::crafter::send_to_owner(world, e);
    loading::send_cargo_patrol_path(world, e);
    crate::teams::update::on_player_init(world, e);
    crate::notify::relationship_port::set_requesting_reputation_update(world, e, true);
    crate::plugins::player_connected(world, e);
}

/// port: ServerMgr.SpawnPlayerSleeping — PlayerInit into this user's sleeper (`persist::sleeper`),
/// then `inventory.SendSnapshot`. `FindSleeping` reads `sleepingPlayerLookup[userID]`, which
/// `StartSleeping` overwrites: of a user's sleepers the last to fall asleep, i.e. the newest
/// player (a user gets a new one only when no sleeper was found). So: sleepers first, then the
/// newest net id — never query order, which is archetype-hash order (a replayed window can hold
/// a save's player and a pinned earlier life). Not ported: destroying any of the user's players
/// clears the lookup (`Remove(userID)`), so vanilla then finds none.
/// inlines: BasePlayer.FindSleeping
#[crate::probe::hit]
pub fn spawn_player_sleeping(
    world: &mut World,
    conn: ConnId,
    who: &PlayerIdentity,
) -> Option<Entity> {
    let (sleeping, _, e) = world
        .query::<(Entity, &Networkable, &Player)>()
        .iter(world)
        .filter(|(_, _, p)| p.userid == who.userid && p.owner.is_none())
        // `Die`'s EndSleeping took a dead one out of the lookup.
        .filter(|(_, _, p)| p.lifestate == life::ALIVE || p.has(flags::SLEEPING))
        .map(|(e, n, p)| (p.has(flags::SLEEPING), n.id.0, e))
        .max_by_key(|&(sleeping, id, _)| (sleeping, id))?;
    if !sleeping {
        tracing::warn!("Player spawning into sleeper that isn't sleeping!");
        kill::kill(world, e);
        return None;
    }
    crate::persist::sleeper::before_resume(world, e);
    player_init(world, e, conn, who);
    crate::persist::sleeper::send_inventory_snapshot(world, e);
    Some(e)
}

/// port: BasePlayer.EndSleeping (flags, network update, the inventory invoke, `ForceCastNoClip`, the collider, the parent).
#[crate::probe::hit]
pub fn end_sleeping(world: &mut World, e: Entity) {
    if !world.get::<Player>(e).is_some_and(|p| p.has(flags::SLEEPING))
        || crate::plugins::event_hooks::one(world, rsf_plugins::Hook::OnPlayerSleepEnd, e)
    {
        return;
    }
    let Some(mut p) = world.get_mut::<Player>(e) else { return };
    p.set(flags::SLEEPING, false);
    super::sleep_time::on_end_sleeping(world, e);
    world.entity_mut(e).insert(NetworkDirty);
    let repeat = end_sleeping_invokes(world, e);
    super::server_fall::set_server_fall(world, e, false);
    crate::metabolism::offline::run_offline_metabolism(world, e, false);
    super::inventory::start_inventory_updates(world, e, repeat);
    crate::plugins::player_hooks::player_collider_enable(world, e);
    super::colliders::refresh_player_collider(world, e);
    crate::parent::disk::on_end_sleeping(world, e);
    super::antihack_life::on_end_sleeping(world, e);
    crate::teams::update::on_end_sleeping(world, e);
    crate::clans::player::on_end_sleeping(world, e);
    crate::combat::pings::on_end_sleeping(world, e);
    crate::plugins::hooks::player_sleep_ended(world, e);
    if let Some(conn) = world.get::<Player>(e).and_then(|p| p.owner) {
        tracing::info!("{conn:?} join: woke up (EndSleeping)");
    }
}

/// BasePlayer.EndSleeping's invokes: ScheduledDeath cancelled, InventoryUpdate's repeat draw
/// (returned: off lockstep `inventory_tick::run_due_updates` runs on it), and under lockstep the
/// vanilla InvokeHandler's InventoryUpdate, TeamUpdate and UpdateClanLastSeen.
pub fn end_sleeping_invokes(world: &mut World, e: Entity) -> f32 {
    use super::inventory_tick::{INVENTORY_UPDATE, TEAM_UPDATE, UPDATE_CLAN_LAST_SEEN};
    use super::invoke_handler::invoke_randomized;
    super::invoke_handler::cancel_invoke(world, e, super::scheduled_death::SCHEDULED_DEATH);
    let repeat = 0.1 * crate::rand::unpinned_range(world, "BasePlayer.EndSleeping", 0.99, 1.01);
    invoke_randomized(world, e, INVENTORY_UPDATE, 1.0, repeat, 0.0);
    if crate::teams::MAX_TEAM_SIZE > 0 {
        invoke_randomized(world, e, TEAM_UPDATE, 1.0, 4.0, 1.0);
    }
    invoke_randomized(world, e, UPDATE_CLAN_LAST_SEEN, 300.0, 300.0, 60.0);
    repeat
}

/// port: BasePlayer.OnDisconnected — the subscriber closed (`net.OnDisconnected` →
/// `CloseSubscriber`); the player stays as a sleeper, or is killed when dead (`persist::sleeper`).
#[crate::probe::hit]
pub fn on_disconnected(world: &mut World, conn: ConnId) {
    let Some(e) = world.resource_mut::<SubscriberIndex>().0.remove(&conn) else {
        return;
    };
    if let Some(sub) = world.entity_mut(e).take::<Subscriber>() {
        let mut groups = world.resource_mut::<super::groups::Groups>();
        for g in sub.subscribed {
            groups.unsubscribe(g, conn);
        }
    }
    super::rpc_server::reset_anti_hack(world, e);
    crate::clans::player::on_disconnected(world, e);
    crate::persist::sleeper::on_disconnected(world, e);
}
