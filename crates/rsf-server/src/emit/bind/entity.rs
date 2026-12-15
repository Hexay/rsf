//! BaseNetworkable / BaseEntity / UnityEngine.Object over the components the hand ports read.

use rsf_emit::unbound;

use super::{EcsCx, H};
use crate::emit::traits::*;
use crate::entity::{flags_port, hierarchy_port, network, state_port};

impl T_BaseNetworkable for EcsCx<'_> {
    T_BaseNetworkable_generated!();
    fn BaseNetworkable__get_isServer(&mut self, _this: H) -> bool {
        true
    }

    fn BaseNetworkable__get_isClient(&mut self, _this: H) -> bool {
        false
    }

    fn BaseNetworkable__GetParentEntity(&mut self, this: H) -> H {
        H::of(crate::entity::networkable_port::get_parent_entity(&self.world, self.e(this)))
    }

    /// `queue` picks the client-side queue; the server-side effect is one update either way.
    fn BaseNetworkable__SendNetworkUpdate(&mut self, this: H, _queue: i32) {
        let e = self.e(this);
        network::send_network_update(&mut self.world, e);
    }

    fn BaseNetworkable__net(&mut self, this: H) -> H {
        let e = self.e(this);
        if self.world.get::<crate::entity::Networkable>(e).is_some() { H::Net(e) } else { H::Null }
    }

    fn BaseNetworkable___transformHandle(&mut self, this: H) -> H {
        H::Tf(self.e(this))
    }

    fn BaseNetworkable__get_UseParallelSaves(&mut self) -> bool {
        crate::entity::networkable_groups_port::use_parallel_saves(&self.world)
    }

    /// A despawned entity's handle is destroyed, not a binding gap ([`EcsCx::e`] would be).
    fn BaseNetworkable__get_IsDestroyed(&mut self, this: H) -> bool {
        let H::Ent(e) = this else { unbound(&format!("IsDestroyed of {this:?}")) };
        crate::entity::networkable_port::is_destroyed(&self.world, e)
    }
}

impl T_BaseNetworkableEx for EcsCx<'_> {
    fn BaseNetworkableEx__IsValid(&mut self, ent: H) -> bool {
        matches!(ent, H::Ent(_)) && self.alive(ent)
    }

    /// C# `(object)ent == null`: a destroyed entity is not real-null.
    fn BaseNetworkableEx__IsRealNull(&mut self, ent: H) -> bool {
        ent == H::Null
    }
}

impl T_BaseEntity for EcsCx<'_> {
    T_BaseEntity_generated!();
    fn BaseEntity__Save__nv(&mut self, this: H, _: H) {
        self.base_save(this)
    }

    fn BaseEntity__StartSetFlags(&mut self, this: H, update_mode: i32) -> H {
        self.start_set_flags(this, update_mode)
    }

    fn BaseEntity__flags(&mut self, this: H) -> i32 {
        crate::base::flags::get(&self.world, self.e(this))
    }

    fn set_BaseEntity__flags(&mut self, this: H, v: i32) {
        let e = self.e(this);
        flags_port::write_raw(&mut self.world, e, v);
    }

    fn BaseEntity__WorldSpaceBounds(&mut self, this: H) -> H {
        let e = self.e(this);
        let o = crate::entity::bounds::world_bounds(&self.world, e).unwrap_or_else(|| unbound("BaseEntity.WorldSpaceBounds of a prefab with no truth bounds"));
        self.hold_obb(o)
    }

    fn BaseEntity__HasFlag(&mut self, this: H, f: i32) -> bool {
        state_port::has_flag(&self.world, self.e(this), f)
    }

    fn BaseEntity__SetFlagLocal(&mut self, this: H, f: i32, b: bool, recursive: bool) {
        let e = self.e(this);
        flags_port::set_flag_local(&mut self.world, e, f, b, recursive);
    }

    fn BaseEntity__GetWorldVelocity(&mut self, this: H) -> rsf_physics::Vec3 {
        crate::deployable::sam::velocity::world_velocity(&self.world, self.e(this))
    }

    fn BaseEntity__ParentHasFlag(&mut self, this: H, f: i32) -> bool {
        flags_port::parent_has_flag(&self.world, self.e(this), f)
    }

    fn BaseEntity__HasChild(&mut self, this: H, c: H) -> bool {
        hierarchy_port::has_child(&self.world, self.e(this), self.e(c))
    }

    fn BaseEntity___OwnerID_k__BackingField(&mut self, this: H) -> u64 {
        crate::deployable::signs::access::owner(&self.world, self.e(this))
    }

    fn set_BaseEntity___OwnerID_k__BackingField(&mut self, this: H, v: u64) {
        let e = self.e(this);
        crate::deployable::signs::access::set_owner(&mut self.world, e, v);
    }

    /// Virtual: BasePlayer's override, else BaseCombatEntity's.
    fn BaseEntity__MaxHealth(&mut self, this: H) -> f32 {
        let e = self.e(this);
        if self.world.get::<crate::entity::player::Player>(e).is_some() {
            crate::entity::player_held::max_health(&self.world, e)
        } else {
            crate::combat::health_port::max_health(&self.world, e)
        }
    }

    fn BaseEntity__ticksSinceStopped(&mut self, this: H) -> i32 {
        let e = self.e(this);
        i32::from(crate::entity::position_tick_vector::ticks(&self.world, e))
    }

    fn set_BaseEntity__ticksSinceStopped(&mut self, this: H, v: i32) {
        let e = self.e(this);
        let n = u8::try_from(v).unwrap_or_else(|_| rsf_emit::unbound("ticksSinceStopped outside u8"));
        crate::entity::position_tick_vector::set_ticks(&mut self.world, e, n);
    }

    /// A BaseVehicle's owner entry (`vehicle::base_vehicle::owner`), else
    /// `entity::base_misc_port::CreatorEntity` (explosives keep their own).
    fn BaseEntity__creatorEntity(&mut self, this: H) -> H {
        if let Some(o) = self.owner_entry(this) {
            return H::of(o.creator);
        }
        let e = self.e(this);
        self.world.get::<crate::entity::base_misc_port::CreatorEntity>(e).map_or(H::Null, |c| H::of(c.0))
    }

    fn set_BaseEntity__creatorEntity(&mut self, this: H, v: H) {
        let c = if v == H::Null { None } else { Some(self.e(v)) };
        if self.owner_entry(this).is_some() {
            return self.update_owner_entry(this, |o| o.creator = c);
        }
        let e = self.e(this);
        self.world.entity_mut(e).insert(crate::entity::base_misc_port::CreatorEntity(c));
    }

    fn BaseEntity__IsTransferProtected(&mut self, this: H) -> bool {
        flags_port::is_transfer_protected(&self.world, self.e(this))
    }

    /// One `isCallingUpdateNetworkGroup` (`network::PendingGroupUpdate`); a player's invoke is
    /// `network::update_network_groups`', everyone else's `InvokeHandler`'s (`position_net`).
    fn BaseEntity__TransformChanged(&mut self, this: H) {
        let e = self.e(this);
        if self.world.get::<crate::entity::player::Player>(e).is_some() {
            crate::entity::net_cache::invalidate(&mut self.world, e);
            let now = self.world.resource::<crate::sim::SimTime>().seconds();
            network::try_schedule_group_update(&mut self.world.entity_mut(e), now);
        } else {
            crate::entity::position_net::transform_changed(&mut self.world, e);
        }
    }
}

impl T_UnityEngine_Object for EcsCx<'_> {
    fn UnityEngine_Object__op_Equality(&mut self, x: H, y: H) -> bool {
        match (self.alive(x), self.alive(y)) {
            (false, false) => true,
            (true, true) => x == y,
            _ => false,
        }
    }

    fn UnityEngine_Object__op_Inequality(&mut self, x: H, y: H) -> bool {
        !self.UnityEngine_Object__op_Equality(x, y)
    }

    fn UnityEngine_Object__op_Implicit(&mut self, exists: H) -> bool {
        self.alive(exists)
    }
}

impl T_UnityEngine_Time for EcsCx<'_> {
    /// Vanilla's fixed-step and lockstep-aware clock, as replays use for parity (CORE.md § Duplicates).
    fn UnityEngine_Time__get_time(&mut self) -> f32 {
        crate::determinism::start::time(&self.world)
    }

    fn UnityEngine_Time__get_timeAsDouble(&mut self) -> f64 {
        crate::determinism::start::time_as_double(&self.world)
    }

    /// The clock's per-frame value, as the hand ports read it (no port wraps it).
    fn UnityEngine_Time__get_deltaTime(&mut self) -> f32 {
        self.world.resource::<crate::sim::SimTime>().delta
    }

    fn UnityEngine_Time__get_realtimeSinceStartup(&mut self) -> f32 {
        crate::events::heli::realtime(&self.world)
    }

    fn UnityEngine_Time__get_realtimeSinceStartupAsDouble(&mut self) -> f64 {
        crate::autoturret::realtime(&self.world)
    }
}

/// A profiling scope: no state; null, so the body's `Dispose` guard skips it.
impl T_TimeWarning for EcsCx<'_> {
    fn TimeWarning__New(&mut self, _name: H, _maxmilliseconds: i32) -> H {
        H::Null
    }
}

impl T_BaseMonoBehaviour for EcsCx<'_> {
    /// A log line: no state (the hand ports log nothing either).
    fn BaseMonoBehaviour__LogEntry__RustLog_EntryType_System_Int32_System_String_System_Single__System_Single(&mut self, _this: H, _log: i32, _level: i32, _fmt: H, _arg1: f32) {}
}
