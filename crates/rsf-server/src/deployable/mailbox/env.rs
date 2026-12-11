//! The engine side of `rsf_deploy::mailbox::MailboxEnv`: the two containers, moves, the drop, the
//! drop sound, DropBox's line of sight, the base loot panel.

use bevy_ecs::prelude::*;
use rsf_deploy::env::Env;
use rsf_deploy::mailbox::{self, Mailbox, MailboxEnv};
use rsf_physics::Vec3 as PVec3;

use crate::base::mailbox::MailboxInput;
use crate::deployable::ctx;
use crate::entity::bounds::{eyes_position, position};
use crate::farming::entity_of;
use crate::item::ItemContainer;
use crate::loot::LootInventory;
use crate::physics::Physics;
use crate::truth::ItemDefinitions;

/// `DropBox.PlayerBehind`'s `GamePhysics.LineOfSight` mask.
const BEHIND_LOS_MASK: i32 = 2_162_688;
/// `DropBox.EyePoint`'s local position. TODO from truth: the extractor dumps no child transforms;
/// this is the mailbox vectors' recorded `EyePoint.position` minus the box position (yaw 0).
const EYE_POINT: [f32; 3] = [0.0, 0.0, -0.5];

pub struct WorldEnv<'w>(pub &'w mut World);

impl WorldEnv<'_> {
    fn ent(&self, id: u64) -> Option<Entity> {
        entity_of(self.0, id)
    }

    fn inventory(&self, m: &Mailbox) -> Option<&ItemContainer> {
        self.0.get::<LootInventory>(self.ent(m.id)?).map(|c| &c.0)
    }

    fn input(&self, m: &Mailbox) -> Option<&ItemContainer> {
        self.0.get::<MailboxInput>(self.ent(m.id)?).map(|c| &c.0)
    }
}

impl Env for WorldEnv<'_> {
    fn can_build(&mut self, player: u64) -> bool {
        entity_of(self.0, player).is_some_and(|p| crate::privilege::lookup::can_build(self.0, p))
    }
}

impl MailboxEnv for WorldEnv<'_> {
    fn inventory_full(&mut self, m: &Mailbox) -> bool {
        self.inventory(m).is_some_and(ItemContainer::is_full)
    }

    fn input_capacity(&mut self, m: &Mailbox) -> i32 {
        self.input(m).map_or(0, |c| c.capacity)
    }

    fn input_slot(&mut self, m: &Mailbox, slot: i32) -> Option<(u64, i32)> {
        let c = self.input(m)?;
        c.slot(slot).map(|i| (c.items[i].uid, c.items[i].itemid))
    }

    fn inventory_slot(&mut self, m: &Mailbox, slot: i32) -> Option<u64> {
        let c = self.inventory(m)?;
        c.slot(slot).map(|i| c.items[i].uid)
    }

    fn move_to_inventory(&mut self, m: &Mailbox, uid: u64) -> bool {
        let Some(e) = self.ent(m.id) else { return false };
        let Some(item) = self.0.get_mut::<MailboxInput>(e).and_then(|mut c| c.0.remove(uid)) else { return false };
        let (pos, amount) = (item.position, item.amount);
        let mut gate = crate::deployable::display::vending_items::stock_gate(self.0, e, &item);
        let back = self.0.resource_scope(|world, defs: Mut<ItemDefinitions>| {
            let mut inv = world.get_mut::<LootInventory>(e)?;
            let r = crate::deployable::display::vending_items::move_into_gated(&mut inv.0, &defs, item, &mut gate);
            inv.0.dirty = true;
            r.err()
        });
        let moved = back.as_ref().is_none_or(|b| b.amount < amount);
        if let Some(mut b) = back
            && let Some(mut c) = self.0.get_mut::<MailboxInput>(e)
        {
            b.position = pos;
            let _ = c.0.insert(b);
        }
        if let Some(mut c) = self.0.get_mut::<MailboxInput>(e) {
            c.0.dirty = true;
        }
        moved
    }

    fn drop_item(&mut self, m: &Mailbox, uid: u64) {
        let Some(e) = self.ent(m.id) else { return };
        let Some(item) = self.0.get_mut::<LootInventory>(e).and_then(|mut c| {
            c.0.dirty = true;
            c.0.remove(uid)
        }) else {
            return;
        };
        let (pos, vel) = crate::loot::drop_point(self.0, e);
        crate::entity::world_item::drop_moving(self.0, item, pos.into(), vel);
    }

    fn drop_sound(&mut self, m: &Mailbox) {
        let Some(e) = self.ent(m.id) else { return };
        let Some(path) = ctx::prefab(self.0, e).and_then(|p| p.fields.base.mailbox.as_ref()?.mail_drop_sound.clone()) else { return };
        let (pos, _) = crate::loot::drop_point(self.0, e);
        crate::combat::effects::run_at(self.0, &path, pos, PVec3::ZERO, 0);
    }

    fn give_achievement(&mut self, player: u64, name: &str) {
        let Some(p) = self.ent(player) else { return };
        ctx::rpc_player(self.0, p, p, "RecieveAchievement", ctx::Args::new().string(name));
    }

    fn player_behind(&mut self, m: &Mailbox, player: u64) -> bool {
        let (Some(e), Some(p)) = (self.ent(m.id), self.ent(player)) else { return false };
        let tf = self.0.get::<crate::entity::Transform>(e).copied().unwrap_or_default();
        let q = crate::building::geom::euler(tf.rotation.into());
        let forward = crate::building::geom::rot(q, rsf_physics::v3(0.0, 0.0, 1.0));
        let at = PVec3::from(tf.position);
        let to = crate::math::unity::normalized_v(position(self.0, p).unwrap_or(at) - at);
        let eye = at + crate::building::geom::rot(q, rsf_physics::v3(EYE_POINT[0], EYE_POINT[1], EYE_POINT[2]));
        let from = eyes_position(self.0, p);
        let los = self.0.resource::<Physics>().game().line_of_sight(from, eye, BEHIND_LOS_MASK, 0.0, 0.0, None);
        crate::math::unity::dot_v(forward, to) <= 0.0 && los
    }

    fn room_authed(&mut self, _m: &Mailbox, _user: u64) -> Option<bool> {
        None
    }

    fn set_flag(&mut self, m: &Mailbox, flag: i32, on: bool) {
        if let Some(e) = self.ent(m.id) {
            ctx::set_local(self.0, e, flag, on);
        }
    }

    fn send_network_update(&mut self, m: &Mailbox) {
        if let Some(e) = self.ent(m.id) {
            ctx::update(self.0, e);
        }
    }

    fn base_stopped_looting(&mut self, m: &mut Mailbox, _player: u64) {
        let Some(e) = self.ent(m.id) else { return };
        crate::loot::panel::set_open(self.0, e, false);
        m.flags = ctx::flags(self.0, e);
    }

    fn base_can_open_loot_panel(&mut self, m: &Mailbox, player: u64, _panel: &str) -> bool {
        let (Some(e), Some(p)) = (self.ent(m.id), self.ent(player)) else { return false };
        crate::base::lock::entity_can_open(self.0, e, p)
    }

    /// The storage's gates with the mailbox's `CanOpenLootPanel`, then the session.
    fn base_player_open_loot(&mut self, m: &mut Mailbox, player: u64, panel: &str) -> bool {
        let (Some(e), Some(p)) = (self.ent(m.id), self.ent(player)) else { return false };
        let user = ctx::userid(self.0, p);
        if !mailbox::can_open_loot_panel(self, m, (player, user), panel) {
            return false;
        }
        let opened = crate::loot::panel::open_loot_panel(self.0, p, e, Some(panel));
        m.flags = ctx::flags(self.0, e);
        opened
    }
}
