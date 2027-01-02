//! The sense tick on the server (rsf-ai `vision`): the entities near a brain as vanilla's player and
//! brain grids return them, their facts and bodies, line of sight through the game physics.
//! Gaps: mounted players count as on foot, a player's head forward is its body rotation.

use bevy_ecs::prelude::*;
use crate::math::cast::MonoClamp;
use rsf_ai::sense::allies::sight_line_broken_by_smoke;
use rsf_ai::senses::{Facts, Senses};
use rsf_ai::vision::{Body, Me, PlayerBody, SightWorld};
use rsf_nav::NavMesh;
use rsf_physics::Vec3 as PVec3;

use super::{Ai, Parts};
use crate::combat::hurt::Combat;
use crate::entity::player::{Player, life, model_flags};
use crate::entity::net_cached::with_query;
use crate::entity::{NetId, NetIndex, Networkable, Transform, bounds};
use crate::npc::Npc;
use crate::truth::Prefabs;

/// `IsLineOccluded`'s mask (`1218519041`).
const SIGHT_MASK: i32 = 1_218_519_041;
/// `Spatial.Grid`'s cell and the server tree's world size (`EntityTree(8096)`).
const CELL: f32 = 32.0;
const GRID_WORLD: f32 = 8096.0;
/// `IsSightLineBrokenBySmoke`'s `GetSmokeAround` range; `AI.smokeGrenadeNpcRadius`.
const SMOKE_RANGE: f32 = 50.0;
const SMOKE_RADIUS: f32 = 4.0;
/// `ModelState.Flag.Sprinting`, `Aiming`.
const SPRINTING: i32 = 0x10;
const AIMING: i32 = 0x80;

fn v(p: PVec3) -> [f32; 3] {
    [p.x, p.y, p.z]
}

pub(crate) fn cell(x: f32) -> i32 {
    let n = (GRID_WORLD / CELL + 0.5) as i32; // as-ok: constants
    crate::math::cast::f32_i32((x + GRID_WORLD * 0.5) / CELL).mono_clamp(0, n - 1)
}

/// `Grid.Query(p, r)` returns something at `q`: its cell is one the square around `p` touches.
fn cells_touch(p: [f32; 3], r: f32, q: [f32; 3]) -> bool {
    [0, 2].into_iter().all(|i| (cell(p[i] - r)..=cell(p[i] + r)).contains(&cell(q[i])))
}

/// The frame's player and brain grids: (is brain, cell x, cell z, net id), sorted. Brain-grid
/// members: animals and player-type NPCs.
#[derive(Default)]
pub struct Grids(Vec<(bool, i32, i32, u64)>);

impl Grids {
    pub fn of(world: &mut World, animals: &[Entity]) -> Grids {
        let key = |brain: bool, n: &Networkable, t: &Transform| (brain, cell(t.position.x), cell(t.position.z), n.id.0);
        let mut v: Vec<_> = with_query::<(&Networkable, &Transform), With<Player>, _>(world, |q, w| q.iter(w).map(|(n, t)| key(false, n, t)).collect());
        with_query::<(&Networkable, &Transform), (With<Npc>, Without<Player>), _>(world, |q, w| v.extend(q.iter(w).map(|(n, t)| key(true, n, t))));
        let w = &*world;
        v.extend(animals.iter().filter(|&&e| w.get::<Player>(e).is_none() && w.get::<Npc>(e).is_none()).filter_map(|&e| Some(key(true, w.get::<Networkable>(e)?, w.get::<Transform>(e)?))));
        v.sort_unstable();
        Grids(v)
    }

    /// `GetPlayersAndBrainsInSphere(p, r, DistanceCheckType.None)`: every player, then every
    /// brain, in the grid cells the square around `p` touches, cell by cell (x outer, z inner).
    /// Within a cell vanilla's order is its HashSet's; ours goes by net id.
    pub fn near(&self, p: [f32; 3], r: f32) -> Vec<u64> {
        let (x0, x1, z0, z1) = (cell(p[0] - r), cell(p[0] + r), cell(p[2] - r), cell(p[2] + r));
        self.0.iter().filter(|k| (x0..=x1).contains(&k.1) && (z0..=z1).contains(&k.2)).map(|k| k.3).collect()
    }
}

/// Before the FSM tick: the sense tick when its refresh interval has passed; true when its
/// `onFireMelee` fired.
pub(super) fn perceive(world: &mut World, e: Entity, ai: &mut Ai, grids: &Grids, parts: &mut Parts, pose: ([f32; 3], [f32; 4]), now: f64) -> bool {
    if now < parts.sight.next_refresh {
        return false;
    }
    let Some(me) = me(world, e, pose, now) else { return false };
    let near = grids.near(me.position, parts.sight.params.long_rect[2]);
    let asked = near.iter().copied().filter(|&id| id != me.id).chain(parts.senses.target);
    super::npc_target::ask(world, ai, e, &parts.senses, asked.collect::<Vec<_>>(), now);
    let mut nav = ai.nav.take();
    let fire_melee = sense(world, e, ai, nav.as_mut().map(|n| &*n.get_mut()), parts, &me, &near, |_, _, _| {});
    ai.nav = nav;
    fire_melee
}

/// `perceive` without the OnNpcTarget asks (the answers given stand) or a navmesh (no food is on it).
/// `observer(senses, player, deltaTime)` is the brain's `ISenseObserver`.
#[allow(clippy::too_many_arguments)]
pub(super) fn sense_observed(world: &World, e: Entity, ai: &Ai, grids: &Grids, parts: &mut Parts, pose: ([f32; 3], [f32; 4]), now: f64, observer: impl FnMut(&mut Senses, u64, f32)) {
    if now < parts.sight.next_refresh {
        return;
    }
    let Some(me) = me(world, e, pose, now) else { return };
    let near = grids.near(me.position, parts.sight.params.long_rect[2]);
    // onFireMelee's only listeners are Wolf2FSM's and TigerFSM's
    let _ = sense(world, e, ai, None, parts, &me, &near, observer);
}

#[allow(clippy::too_many_arguments)]
fn sense(world: &World, e: Entity, ai: &Ai, nav: Option<&NavMesh>, parts: &mut Parts, me: &Me, near: &[u64], observer: impl FnMut(&mut Senses, u64, f32)) -> bool {
    let mut sw = ServerSight { me: Some(e), ..ServerSight::new(world, ai) };
    let Parts { sight, senses, detect, agent, critter, .. } = parts;
    let mut env = super::detect::ServerDetect { sight: ServerSight { me: Some(e), ..ServerSight::new(world, ai) }, agent: agent.as_ref(), nav };
    let mut fire_melee = false;
    let hearing = critter.as_mut().map(|c| &mut c.hearing);
    sight.tick_observed(senses, &mut sw, me, near, observer, |sight, s| fire_melee = super::detect::run(detect, sight, s, &mut env, me, hearing));
    fire_melee
}

/// The senses' target's facts, when it can still be targeted (else the tick's `FindTarget`
/// clears it).
pub fn target_facts(world: &mut World, e: Entity, ai: &Ai, senses: &Senses) -> Option<Facts> {
    let now = crate::clocks::vanilla::time(world);
    super::npc_target::ask(world, ai, e, senses, senses.target, now);
    target_facts_read(world, e, ai, senses, now)
}

/// `target_facts` without the OnNpcTarget ask.
pub fn target_facts_read(world: &World, e: Entity, ai: &Ai, senses: &Senses, now: f64) -> Option<Facts> {
    let f = ServerSight { me: Some(e), ..ServerSight::new(world, ai) }.facts(senses.target?)?;
    senses.can_target(Some(&f), now).then_some(f)
}

pub struct ServerSight<'w> {
    pub world: &'w World,
    pub ai: &'w Ai,
    /// The perceiving brain: its OnNpcTarget answers (`npc_target`).
    pub me: Option<Entity>,
}

impl<'w> ServerSight<'w> {
    pub fn new(world: &'w World, ai: &'w Ai) -> Self {
        Self { world, ai, me: None }
    }
}

impl ServerSight<'_> {
    fn entity(&self, id: u64) -> Option<Entity> {
        self.world.resource::<NetIndex>().0.get(&NetId(id)).copied()
    }

    /// The `SenseComponent` team of a Gen2 prefab (its `senses.team` asset in gen2.json).
    fn team(&self, e: Entity) -> Option<String> {
        let n = self.world.get::<Networkable>(e)?;
        self.ai.teams.get(&n.prefab_id).cloned()
    }
}

impl SightWorld for ServerSight<'_> {
    fn facts(&self, id: u64) -> Option<Facts> {
        let e = self.entity(id)?;
        let w = self.world;
        let pos = w.get::<Transform>(e)?.position;
        let player = w.get::<Player>(e);
        let npc_player = crate::npc::is(w, e);
        Some(Facts {
            id,
            player: player.is_some() || npc_player,
            npc: npc_player || crate::animal::is(w, e),
            destroyed: false,
            transfer_protected: false,
            dead: player.map_or_else(|| w.get::<Combat>(e).is_some_and(|c| c.dead), |p| p.lifestate == life::DEAD),
            in_safe_zone: crate::world::safe_zone_trigger::entity_in_safe_zone(w, e),
            team: self.team(e),
            position: [pos.x, pos.y, pos.z],
            plugin_refused: self.me.is_some_and(|me| super::npc_target::refused(w, me, id)),
            ignored: crate::npc::ignored::contains(w, e) || ((player.is_some() || npc_player) && crate::npc::ignored::all_players(w)),
        })
    }

    fn body(&self, id: u64) -> Option<Body> {
        let e = self.entity(id)?;
        let w = self.world;
        let pos = w.get::<Transform>(e)?.position;
        let n = w.get::<Networkable>(e)?;
        let size_y = w.resource::<Prefabs>().get(n.prefab_id).and_then(|p| p.bounds).map_or(0.0, |b| b.extents.y * 2.0);
        let r = bounds::rotation_of(w, e);
        let player = w.get::<Player>(e).map(|p| {
            let f = p.model_state.flags;
            PlayerBody {
                eyes: v(bounds::eyes_position(w, e)),
                head_forward: v(crate::combat::player::body_forward(w, e)),
                ducked: f & model_flags::DUCKED != 0,
                running: f & SPRINTING != 0,
                aiming: f & AIMING != 0,
                scares_when_aimed: true,
                vehicle: None,
            }
        });
        Some(Body { position: [pos.x, pos.y, pos.z], rotation: [r.x, r.y, r.z, r.w], size_y, player })
    }

    fn line_occluded(&mut self, a: [f32; 3], b: [f32; 3]) -> bool {
        occluded(self.world, a, b, SIGHT_MASK)
    }

    fn smoke_between(&self, a: [f32; 3], b: [f32; 3]) -> bool {
        super::hazards::with_read(self.world, |m| {
            let around: Vec<_> = m.smoke.iter().copied().filter(|&s| cells_touch(a, SMOKE_RANGE, s)).collect();
            sight_line_broken_by_smoke(a, b, &around, SMOKE_RADIUS)
        })
        .unwrap_or(false)
    }
}

/// `Senses.IsLineOccluded(a, b, mask)`.
pub(crate) fn occluded(world: &World, a: [f32; 3], b: [f32; 3], mask: i32) -> bool {
    let (a, b) = (rsf_physics::v3(a[0], a[1], a[2]), rsf_physics::v3(b[0], b[1], b[2]));
    let d = b - a;
    let len = d.length();
    let Some(ph) = world.get_resource::<crate::physics::Physics>() else { return false };
    len > 0.0 && ph.game().trace(a, d * (1.0 / len), 0.0, len, mask, None).is_some()
}

/// The brain's owner for the sense tick, at the agent's pose when it has one.
pub fn me(world: &World, e: Entity, pose: ([f32; 3], [f32; 4]), now: f64) -> Option<Me> {
    let n = world.get::<Networkable>(e)?;
    let prefab = world.resource::<Prefabs>().get(n.prefab_id)?;
    let b = prefab.bounds?;
    let s = bounds::scale_of(world, e);
    let mut me = Me::new(n.id.0, pose.0, pose.1, v(s), v(b.center), v(b.extents));
    if prefab.is("ScientistNPC2") {
        // TODO(exact): an animal's IsInCombat (the same flag) is left false
        me.in_combat = crate::base::flags::has(world, e, crate::base::flags::RESERVED3);
        me.center = crate::npc::sci2::eye_position(world, e, pose.0);
    }
    me.day = !crate::metabolism::sun::is_night(world);
    me.now = now;
    Some(me)
}
