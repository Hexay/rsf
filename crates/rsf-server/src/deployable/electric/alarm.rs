//! SmartAlarm: its notification text and subscriptions, the setup RPCs, and the disk Save/Load.
//! No Companion server, so nothing is ever sent or subscribed (`IOStateChanged`'s notify half).

use bevy_ecs::prelude::*;
use rsf_proto::generated::protobuf::{Entity as ProtoEntity, SmartAlarm};

use super::can_build;
use crate::base::flags::RESERVED6;
use crate::deployable::ctx::{self, Args, ReadOr, Rpc};
use crate::entity::rpc_server::RpcError;

/// `SmartAlarm._notificationTitle` / `_notificationBody` (null after a Load without them) and
/// `_subscriptions` (a HashSet without removals: insertion order).
#[derive(Component, Debug, Clone, PartialEq)]
pub struct AlarmText {
    pub title: Option<String>,
    pub body: Option<String>,
    pub subscriptions: Vec<u64>,
}

impl Default for AlarmText {
    fn default() -> Self {
        init_shared()
    }
}

/// port: SmartAlarm.InitShared — the default phrases' English text.
#[crate::probe::hit]
fn init_shared() -> AlarmText {
    AlarmText { title: Some("Alarm".into()), body: Some("Your base is under attack!".into()), subscriptions: Vec::new() }
}

/// `CanInteract` and, under a cupboard, `CanAdministrate` (approximated by `CanBuild`).
fn may_configure(world: &World, player: Entity) -> bool {
    crate::base::door::can_interact(world, player, false) && can_build(world, player)
}

/// port: SmartAlarm.StartSetupNotification — `SetupNotification(title, body)` to the asker.
#[crate::probe::hit]
pub fn start_setup(world: &mut World, rpc: &Rpc) -> Result<(), RpcError> {
    if !may_configure(world, rpc.player) {
        return Ok(());
    }
    let text = world.get::<AlarmText>(rpc.target).cloned().unwrap_or_default();
    let args = Args::new().string(text.title.as_deref().unwrap_or("")).string(text.body.as_deref().unwrap_or(""));
    ctx::rpc_player(world, rpc.target, rpc.player, "SetupNotification", args);
    Ok(())
}

/// port: SmartAlarm.SetNotificationTextImpl — non-blank title (≤128) and body (≤512) replace
/// the old ones; `Reserved6` with a queued update.
#[crate::probe::hit]
pub fn set_text(world: &mut World, rpc: &Rpc) -> Result<(), RpcError> {
    if !may_configure(world, rpc.player) {
        return Ok(());
    }
    let mut r = rpc.read();
    let title = r.game_string(128).or_kick(rpc)?;
    let body = r.game_string(512).or_kick(rpc)?;
    let mut text = world.get::<AlarmText>(rpc.target).cloned().unwrap_or_default();
    if !title.trim().is_empty() {
        text.title = Some(title);
    }
    if !body.trim().is_empty() {
        text.body = Some(body);
    }
    world.entity_mut(rpc.target).insert(text);
    ctx::set(world, rpc.target, RESERVED6, true);
    Ok(())
}

/// port: SmartAlarm.Load — fromDisk with a `smartAlarm`: title, body, subscriptions.
#[crate::probe::hit]
pub fn load(world: &mut World, e: Entity, disk: &ProtoEntity) {
    if let Some(s) = disk.smart_alarm.as_deref() {
        let mut subscriptions = Vec::with_capacity(s.subscriptions.len());
        for id in &s.subscriptions {
            if !subscriptions.contains(id) {
                subscriptions.push(*id);
            }
        }
        world.entity_mut(e).insert(AlarmText { title: s.notification_title.clone(), body: s.notification_body.clone(), subscriptions });
    }
}

/// port: SmartAlarm.Save — forDisk only (the caller's check).
#[crate::probe::hit]
pub fn save(text: Option<&AlarmText>) -> SmartAlarm {
    let t = text.cloned().unwrap_or_default();
    SmartAlarm { subscriptions: t.subscriptions, notification_title: t.title, notification_body: t.body }
}
