//! BasePlayer over the `Player` component and its hand ports.

use super::{EcsCx, H};
use crate::emit::traits::*;
use crate::entity::player::Player;
use crate::entity::{player_flags, player_move};

impl EcsCx<'_> {
    fn player(&mut self, this: H) -> bevy_ecs::world::Mut<'_, Player> {
        let e = self.e(this);
        self.world.get_mut::<Player>(e).unwrap_or_else(|| rsf_emit::unbound(&format!("BasePlayer field of a non-player {e:?}")))
    }
}

impl T_BasePlayer for EcsCx<'_> {
    fn BasePlayer__playerFlags(&mut self, this: H) -> i32 {
        self.player(this).flags
    }

    fn set_BasePlayer__playerFlags(&mut self, this: H, v: i32) {
        self.player(this).flags = v;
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

    fn BasePlayer__IsSwimming__System_Single_System_Single_System_Boolean(&mut self, water_factor: f32, upright_collider_height: f32, was_swimming: bool) -> bool {
        player_move::is_swimming_upright(water_factor, upright_collider_height, was_swimming)
    }
}
