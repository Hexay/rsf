//! BasePlayer over the `Player` component and its hand ports.

use super::{EcsCx, H};
use crate::emit::traits::*;
use crate::entity::player::Player;
use crate::entity::life_story::TimeCategory;
use crate::entity::{estimated, player_flags, player_move};
use rsf_physics::Vec3;

impl EcsCx<'_> {
    fn player(&mut self, this: H) -> bevy_ecs::world::Mut<'_, Player> {
        let e = self.e(this);
        self.world.get_mut::<Player>(e).unwrap_or_else(|| rsf_emit::unbound(&format!("BasePlayer field of a non-player {e:?}")))
    }
}

impl T_BasePlayer for EcsCx<'_> {
    T_BasePlayer_generated!();
    fn BasePlayer__playerFlags(&mut self, this: H) -> i32 {
        let e = self.e(this);
        player_flags::get(&self.world, e).unwrap_or_else(|| rsf_emit::unbound(&format!("BasePlayer.playerFlags of a non-player {e:?}")))
    }

    fn set_BasePlayer__playerFlags(&mut self, this: H, v: i32) {
        let e = self.e(this);
        if !player_flags::put(&mut self.world, e, v) {
            rsf_emit::unbound(&format!("BasePlayer.playerFlags of a non-player {e:?}"))
        }
    }

    fn BasePlayer__HasPlayerFlag__BasePlayer_PlayerFlags(&mut self, this: H, f: i32) -> bool {
        player_flags::has_player_flag(&self.world, self.e(this), f)
    }

    /// `[AggressiveInlining]`: vanilla records no call, so not through the probed `has_flags`
    /// (see `player_flags::has_player_flag`).
    fn BasePlayer__HasPlayerFlag__BasePlayer_PlayerFlags_BasePlayer_PlayerFlags(&mut self, flags: i32, f: i32) -> bool {
        flags & f == f
    }

    fn BasePlayer__IsSleeping(&mut self, this: H) -> bool {
        player_flags::is_sleeping(&self.world, self.e(this))
    }

    fn BasePlayer__IsIncapacitated(&mut self, this: H) -> bool {
        player_flags::is_incapacitated(&self.world, self.e(this))
    }

    fn BasePlayer__IsWounded(&mut self, this: H) -> bool {
        crate::combat::wounded::is_wounded(&self.world, self.e(this))
    }

    fn BasePlayer__IsCrawling__0(&mut self, this: H) -> bool {
        crate::combat::wounded::is_crawling(&self.world, self.e(this))
    }

    fn BasePlayer__GetMounted(&mut self, this: H) -> H {
        H::of(player_flags::get_mounted(&self.world, self.e(this)))
    }

    fn BasePlayer__GetMountedVehicle(&mut self, this: H) -> H {
        H::of(player_flags::get_mounted_vehicle(&self.world, self.e(this)))
    }

    fn BasePlayer__get_isMounted(&mut self, this: H) -> bool {
        player_flags::is_mounted(&self.world, self.e(this))
    }

    fn BasePlayer__IsSwimming__System_Single(&mut self, water_factor: f32) -> bool {
        player_move::is_swimming_factor(water_factor)
    }

    /// `None` = `NegativeInfinity`; a replay's pinned start when ours has none.
    fn BasePlayer__lastWoundedStartTime(&mut self, this: H) -> f32 {
        crate::combat::wounded::wounded_start(&self.world, self.e(this)).unwrap_or(f32::NEG_INFINITY)
    }

    fn set_BasePlayer__lastWoundedStartTime(&mut self, this: H, v: f32) {
        let e = self.e(this);
        crate::combat::state::state(&mut self.world, e).wounding.started = Some(v);
    }

    fn BasePlayer__EligibleForWounding(&mut self, this: H, info: H) -> bool {
        let (e, info) = (self.e(this), self.hit(info).clone());
        crate::combat::wounded::eligible_hooked(&mut self.world, e, &info)
    }

    fn BasePlayer__BecomeWounded(&mut self, this: H, info: H) {
        let (e, info) = (self.e(this), (info != H::Null).then(|| self.hit(info).clone()));
        crate::combat::wounded::become_wounded(&mut self.world, e, info.as_ref())
    }

    fn BasePlayer___estimatedVelocity_k__BackingField(&mut self, this: H) -> Vec3 {
        estimated::stored(&self.world, self.e(this)).velocity
    }

    fn set_BasePlayer___estimatedVelocity_k__BackingField(&mut self, this: H, v: Vec3) {
        let e = self.e(this);
        estimated::store(&mut self.world, e, |s| s.velocity = v);
    }

    fn BasePlayer___estimatedSpeed_k__BackingField(&mut self, this: H) -> f32 {
        estimated::stored(&self.world, self.e(this)).speed
    }

    fn set_BasePlayer___estimatedSpeed_k__BackingField(&mut self, this: H, v: f32) {
        let e = self.e(this);
        estimated::store(&mut self.world, e, |s| s.speed = v);
    }

    fn BasePlayer___estimatedSpeed2D_k__BackingField(&mut self, this: H) -> f32 {
        estimated::stored(&self.world, self.e(this)).speed_2d
    }

    fn set_BasePlayer___estimatedSpeed2D_k__BackingField(&mut self, this: H, v: f32) {
        let e = self.e(this);
        estimated::store(&mut self.world, e, |s| s.speed_2d = v);
    }

    fn BasePlayer__get_currentCraftLevel(&mut self, this: H) -> f32 {
        let e = self.e(this);
        crate::craft::workbench::current_craft_level(&mut self.world, e)
    }

    fn BasePlayer__SetPlayerFlag(&mut self, this: H, f: i32, b: bool) {
        let e = self.e(this);
        crate::entity::sash::set_player_flag(&mut self.world, e, f, b)
    }

    fn BasePlayer__SendActiveWorkbenchIfChanged(&mut self, this: H) {
        let e = self.e(this);
        crate::craft::workbench::send_active_workbench_if_changed(&mut self.world, e)
    }

    fn BasePlayer___currentTimeCategory_k__BackingField(&mut self, this: H) -> i32 {
        self.world.get::<TimeCategory>(self.e(this)).map_or(0, |c| c.current)
    }

    fn set_BasePlayer___currentTimeCategory_k__BackingField(&mut self, this: H, v: i32) {
        let e = self.e(this);
        // live callers hold TimeCategory already (life_story::set_time_category); a bench player may not
        match self.world.get_mut::<TimeCategory>(e) {
            Some(mut c) => c.current = v,
            None if v == 0 => {}
            None => _ = self.world.entity_mut(e).insert(TimeCategory::with_current(v)),
        }
    }

    /// A handle only for the null test (`hasPreviousLife`).
    fn BasePlayer__previousLifeStory(&mut self, this: H) -> H {
        let e = self.e(this);
        let some = self.world.get::<crate::combat::state::CombatState>(e).is_some_and(|s| s.previous_life.is_some());
        if some { H::Part(e, "previousLifeStory") } else { H::Null }
    }

    fn set_BasePlayer___desyncTimeRaw_k__BackingField(&mut self, this: H, v: f32) {
        self.player(this).desync_time_raw = v;
    }

    fn BasePlayer___desyncTimeRaw_k__BackingField(&mut self, this: H) -> f32 {
        self.player(this).desync_time_raw
    }

    fn BasePlayer__IsSwimming__System_Single_System_Single_System_Boolean(&mut self, water_factor: f32, upright_collider_height: f32, was_swimming: bool) -> bool {
        player_move::is_swimming_upright(water_factor, upright_collider_height, was_swimming)
    }
}
