//! `SenseHost` for [`Live`]: the player and brain grids, candidates' facts, the owner's eyes and
//! sight (game physics LOS).

use bevy_ecs::prelude::*;
use crate::math::cast::MonoClamp;
use rsf_ai::math::{V3, distance};
use rsf_npc::senses::{Facts, SenseHost};

use super::Live;
use super::host::{pv, v};
use crate::entity::net_cached::with_query;
use crate::entity::player::{Player, model_flags};
use crate::entity::{Networkable, Transform, bounds};
use crate::npc::Npc;

/// The server tree's grid (`Spatial.Grid`, 32 m cells over 8096 m).
const CELL: f32 = 32.0;
const GRID_WORLD: f32 = 8096.0;

fn cell(x: f32) -> i32 {
    crate::math::cast::f32_i32((x + GRID_WORLD * 0.5) / CELL).mono_clamp(0, (GRID_WORLD / CELL + 0.5) as i32 - 1) // as-ok: constants
}

/// The players or brains (NPCs are both) within `range` of `p` but `me`, in grid order (cell x, cell z; net id
/// within a cell, vanilla's is HashSet order).
pub fn in_sphere(world: &mut World, me: Entity, p: V3, range: f32, brains: bool) -> Vec<u64> {
    let near = |(e, n, t): (Entity, &Networkable, &Transform)| {
        (e != me && distance(v(t.position), p) <= range).then(|| (cell(t.position.x), cell(t.position.z), n.id.0))
    };
    let mut out: Vec<(i32, i32, u64)> = with_query::<(Entity, &Networkable, &Transform), With<Npc>, _>(world, |q, w| q.iter(w).filter_map(near).collect());
    if brains {
        let animals = crate::animal::brain::scan::animals(world);
        let w = &*world;
        out.extend(animals.iter().filter(|&&e| !crate::npc::is(w, e)).filter_map(|&e| near((e, w.get(e)?, w.get(e)?))));
    } else {
        with_query::<(Entity, &Networkable, &Transform), (With<Player>, Without<Npc>), _>(world, |q, w| out.extend(q.iter(w).filter_map(near)));
    }
    out.sort_unstable();
    out.into_iter().map(|k| k.2).collect()
}

impl Live<'_> {
    pub(super) fn eyes(&self) -> V3 {
        pv(bounds::eyes_position(self.w, self.e))
    }

    pub(super) fn body_forward(&self) -> V3 {
        pv(crate::combat::player::body_forward(self.w, self.e))
    }

    /// `IAIAttack.CanSeeTarget`: ScarecrowNPC's centre-to-centre `IsVisible`, else
    /// HumanNPC's (a non-player is always seen; a player per `IsPlayerVisibleToUs`).
    pub(super) fn sees(&self, id: u64) -> bool {
        let Some(t) = self.ent(id) else { return false };
        if crate::npc::is_scarecrow(self.w, self.e) {
            let (from, to) = (bounds::center_point(self.w, self.e), bounds::center_point(self.w, t));
            let seen = crate::entity::guards::visible_from(self.w, t, from, to, f32::INFINITY);
            if tracing::enabled!(target: "rsf_server::npc", tracing::Level::TRACE) {
                let f = self.w.resource::<crate::sim::SimTime>().frame;
                tracing::trace!(target: "rsf_server::npc", "npc sees f{f} {} -> {id} {from:?} {to:?} {seen}", self.uid);
            }
            return seen;
        }
        if !self.is_player_like(t) {
            return true;
        }
        let seen = self.player_visible(self.uid, id, [0.0; 3]);
        if tracing::enabled!(target: "rsf_server::npc", tracing::Level::TRACE) {
            let f = self.w.resource::<crate::sim::SimTime>().frame;
            tracing::trace!(target: "rsf_server::npc", "npc sees f{f} {} -> {id} {:?} {seen}", self.uid, self.pos_of(id));
        }
        seen
    }
}

impl SenseHost for Live<'_> {
    fn time(&self) -> f32 {
        self.now()
    }
    fn realtime(&self) -> f32 {
        self.rt()
    }
    fn owner_pos(&mut self) -> V3 {
        self.me()
    }
    fn owner_forward(&mut self) -> V3 {
        self.body_forward()
    }
    fn facts(&mut self, id: u64) -> Option<Facts> {
        let e = self.ent(id)?;
        let w = &*self.w;
        let pos = v(w.get::<Transform>(e)?.position);
        let prefab_id = w.get::<Networkable>(e).map_or(0, |n| n.prefab_id);
        let (health, _, dead) = self.health_of(e);
        let npc_player = crate::npc::is(w, e);
        let animal = crate::animal::is(w, e);
        let player = w.get::<Player>(e);
        Some(Facts {
            pos,
            health,
            prefab_id,
            transfer_protected: crate::base::flags::has(w, e, crate::base::flags::PROTECTED),
            player: player.is_some() || npc_player,
            npc: npc_player || animal,
            pet: false,
            scarecrow: crate::npc::is_scarecrow(w, e),
            base_npc: animal,
            combat: player.is_some() || w.get::<crate::combat::hurt::Combat>(e).is_some(),
            dead,
            in_tutorial: player.is_some() && crate::entity::player_flags::is_in_tutorial(w, e),
            ducked: player.is_some_and(|p| p.model_state.flags & model_flags::DUCKED != 0),
        })
    }
    fn players_in_sphere(&mut self, pos: V3, range: f32) -> Vec<u64> {
        in_sphere(self.w, self.e, pos, range, false)
    }
    fn brains_in_sphere(&mut self, pos: V3, range: f32) -> Vec<u64> {
        in_sphere(self.w, self.e, pos, range, true)
    }
    fn in_safe_zone(&mut self, id: u64) -> bool {
        rsf_npc::host::Host::in_safe_zone(self, id)
    }
    fn last_noise(&mut self, id: u64) -> (f32, V3) {
        let n = self.ent(id).map(|e| crate::combat::health_port::last_noise(self.w, e)).unwrap_or_default();
        (n.time, pv(n.position))
    }
    fn is_hostile(&mut self, id: u64) -> bool {
        self.ent(id).is_some_and(|e| crate::combat::state::is_hostile(self.w, e))
    }
    fn can_see(&mut self, id: u64) -> bool {
        self.sees(id)
    }
    fn ignore_players(&self) -> bool {
        crate::npc::ignored::all_players(self.w)
    }
    fn on_ignore_list(&self, id: u64) -> bool {
        self.ent(id).is_some_and(|e| crate::npc::ignored::contains(self.w, e))
    }
    fn accurate_vision_distance(&self) -> bool {
        crate::conn::convars::flag(self.w, "ai.accuratevisiondistance", true)
    }
}
