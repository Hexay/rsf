//! [`HeldWorld`]: `rsf_deploy::racks::held::HeldEnv` over a world [`Held`] — the hand / holster
//! visibility and backpack-shield ports run on a copy, written back by [`put_back`].

use bevy_ecs::prelude::*;
use rsf_deploy::env::Env;
use rsf_deploy::racks::held::{Backpack, Held as PortHeld, HeldEnv, VisState};

use crate::entity::held::{Held, hand_bone, set_limit_networking, unparent};
use crate::entity::holster::{Vis, holster_info};
use crate::entity::inventory::PlayerInventory;
use crate::entity::network::send_network_group_change;
use crate::entity::saved::LimitNetworking;
use crate::entity::{NetId, NetworkDirty, Networkable};
use crate::farming::entity_of;
use crate::truth::{ItemDefinitions, Prefabs};

pub struct HeldWorld<'w> {
    pub world: &'w mut World,
    /// Held entities whose flags changed inside a port (their `SendNetworkUpdate`).
    dirty: Vec<u64>,
    /// `(entity, old, next)` of each flag change: a shield's `OnFlagsChanged` runs once it is put back.
    changes: Vec<(u64, i32, i32)>,
}

impl<'w> HeldWorld<'w> {
    fn new(world: &'w mut World) -> Self {
        Self { world, dirty: Vec::new(), changes: Vec::new() }
    }
}

/// `HeldEntity.UpdateShieldState` on held entity `e`.
pub fn update_shield_state(world: &mut World, e: Entity, held: bool) {
    let Some(mut h) = to_port(world, e) else { return };
    let mut env = HeldWorld::new(world);
    rsf_deploy::racks::held::update_shield_state(&mut env, &mut h, held);
    if env.dirty.contains(&h.id) {
        put_back(world, e, &h, true);
    }
}

/// `f` (a `racks::held` visibility port) on held entity `e`, then `UpdateHeldItemVisibility`'s
/// `SendNetworkUpdate` when it switched.
pub fn show(world: &mut World, e: Entity, f: fn(&mut dyn HeldEnv, &mut PortHeld) -> bool) -> bool {
    let Some(mut h) = to_port(world, e) else { return false };
    let mut env = HeldWorld::new(world);
    let switched = f(&mut env, &mut h);
    let dirty = env.dirty.contains(&h.id);
    put_back(world, e, &h, switched || dirty);
    switched
}

fn to_port(world: &World, e: Entity) -> Option<PortHeld> {
    let held = world.get::<Held>(e)?;
    let net = world.get::<Networkable>(e)?;
    Some(PortHeld {
        id: net.id.0,
        flags: held.flags,
        vis: match held.vis {
            Vis::Invis => VisState::Invis,
            Vis::Hand => VisState::Hand,
            Vis::Holster => VisState::Holster,
        },
        limit_networking: world.get::<LimitNetworking>(e).is_some(),
        can_be_used_with_shield: world.resource::<Prefabs>().get(net.prefab_id).is_some_and(|p| p.can_be_used_with_shield),
        hand_bone: hand_bone(world, e),
        holster_bone: holster_info(world, e).map_or(0, |h| h.bone),
    })
}

/// The port's state onto the world: vis and flags, then `limitNetworking`, then the send.
fn put_back(world: &mut World, e: Entity, h: &PortHeld, send: bool) {
    if let Some(mut held) = world.get_mut::<Held>(e) {
        held.flags = h.flags;
        held.vis = match h.vis {
            VisState::Hand => Vis::Hand,
            VisState::Holster => Vis::Holster,
            VisState::Invis | VisState::Unset | VisState::GenericVis => Vis::Invis,
        };
    }
    set_limit_networking(world, e, h.limit_networking);
    if send {
        world.entity_mut(e).insert(NetworkDirty);
    }
}

impl Env for HeldWorld<'_> {
    fn can_build(&mut self, player: u64) -> bool {
        entity_of(self.world, player).is_some_and(|p| crate::privilege::lookup::can_build(self.world, p))
    }
}

impl HeldEnv for HeldWorld<'_> {
    fn owner_player(&mut self, held: u64) -> Option<u64> {
        let p = crate::entity::held_port::get_owner_player(self.world, entity_of(self.world, held)?)?;
        self.world.get::<Networkable>(p).map(|n| n.id.0)
    }

    /// `SetParent(parent, bone)` of a held entity: the same parent only moves the bone; a new one
    /// is joined in its group (as `SetOwnerPlayer`).
    fn set_parent(&mut self, held: u64, parent: Option<u64>, bone: u32) {
        let Some(e) = entity_of(self.world, held) else { return };
        let Some(p) = parent else {
            unparent(self.world, e);
            if let Some(mut h) = self.world.get_mut::<Held>(e) {
                h.bone = bone;
            }
            return;
        };
        let group = entity_of(self.world, p).and_then(|p| self.world.get::<Networkable>(p)?.group);
        let Some(mut h) = self.world.get_mut::<Held>(e) else { return };
        let was = h.owner.replace(NetId(p));
        h.bone = bone;
        let same = was == Some(NetId(p));
        crate::children::links::relink_ids(self.world, e, was, Some(NetId(p)));
        if !same
            && let Some(g) = group
            && crate::entity::groups::switch_group(self.world, e, g)
        {
            send_network_group_change(self.world, e);
        }
        crate::entity::held::end_set_parent(self.world, e);
    }

    fn flags_changed(&mut self, h: &PortHeld, old: i32) {
        self.changes.push((h.id, old, h.flags));
        if let Some(mut held) = entity_of(self.world, h.id).and_then(|e| self.world.get_mut::<Held>(e)) {
            held.flags = h.flags;
        }
        self.dirty.push(h.id);
    }

    fn backpack(&mut self, player: u64) -> Option<Backpack> {
        let inv = self.world.get::<PlayerInventory>(entity_of(self.world, player)?)?;
        let item = crate::item::take::any_backpack(&inv.containers)?;
        Some(Backpack {
            shield: self.world.resource::<ItemDefinitions>().get(item.itemid).is_some_and(|d| d.shield),
            broken: item.is_broken(),
            held: (item.held_entity != 0).then_some(item.held_entity),
        })
    }

    fn wants_shield_on_back(&mut self, player: u64) -> bool {
        entity_of(self.world, player)
            .is_some_and(|p| crate::entity::shield::wants_on_back(self.world, p))
    }

    fn take_held(&mut self, id: u64) -> Option<PortHeld> {
        to_port(self.world, entity_of(self.world, id)?)
    }

    fn put_held(&mut self, h: PortHeld) {
        let Some(e) = entity_of(self.world, h.id) else { return };
        let send = self.dirty.contains(&h.id);
        put_back(self.world, e, &h, send);
        for (id, old, next) in std::mem::take(&mut self.changes) {
            if id == h.id {
                crate::entity::shield::on_flags_changed(self.world, e, old, next);
            }
        }
    }
}
