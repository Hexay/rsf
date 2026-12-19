//! The IO work queues' host side: [`ServerEnv`] answers rsf-io's engine questions (sun, line of
//! sight, the shared random stream), and the solar panel / water wheel / water catcher entities get
//! their host state at `ServerInit`. See docs/server/DEPLOYABLES.md § IO graph.

use bevy_ecs::prelude::*;
use rsf_io::env::{Env, Splashable, Sun};
use rsf_io::graph::Io;
use rsf_io::kind::Kind;

use super::plugin_hooks::{self, ScopeWorld};
use crate::entity::{Networkable, Transform};

/// The world behind rsf-io's [`Env`], with the graph's entities by net id.
pub struct ServerEnv<'w> {
    pub world: ScopeWorld<'w>,
    pub ents: &'w super::Ents,
}

impl rsf_io::env::Host for ServerEnv<'_> {}

impl Env for ServerEnv<'_> {
    fn sun(&mut self) -> Option<Sun> {
        let sun = crate::metabolism::sun::now(&self.world.get())?;
        let d = crate::metabolism::sun::direction(&self.world.get())?;
        Some(Sun { night: sun.is_night(), direction: [d.x, d.y, d.z] })
    }

    fn is_visible(&mut self, id: u64, p: [f32; 3], max: f32) -> bool {
        // a splash target is no IO entity
        let e = self.ents.get(&id).copied().or_else(|| self.world.get().resource::<crate::entity::NetIndex>().0.get(&crate::entity::NetId(id)).copied());
        let Some(e) = e else { return false };
        crate::entity::guards::is_visible_from(&self.world.get(), e, rsf_physics::v3(p[0], p[1], p[2]), max)
    }

    fn ocean_noise_speed(&mut self, id: u64) -> f32 {
        let Some(&e) = self.ents.get(&id) else { return 1.0 };
        let Some(p) = self.world.get().get::<Transform>(e).map(|t| t.position) else { return 1.0 };
        let scaling = crate::deployable::ctx::prefab(&self.world.get(), e)
            .and_then(|p| p.io.as_ref()?.get("oceanPowerScaling")?.as_f64())
            .unwrap_or(1.0) as f32;
        rsf_io::wheel::ocean_noise_speed(super::clock(&self.world.get()).time, [p.x, p.y, p.z], scaling)
    }

    fn count_detected_players(&mut self, id: u64) -> i32 {
        super::detector::count_detected_players(&self.world.get(), self.ents, id)
    }

    fn laser_sees(&mut self, id: u64) -> Option<bool> {
        super::laser::sees(&self.world.get(), self.ents, id)
    }

    fn fog_motion_sees(&mut self, id: u64) -> bool {
        super::fog::motion_sees(&self.world.get(), self.ents, id)
    }

    fn wheel_mountable(&mut self, id: u64) -> Option<(bool, bool)> {
        super::wheel::mountable_state(&self.world.get(), id)
    }

    fn climate(&mut self, what: rsf_io::env::Climate, pos: [f32; 3]) -> f32 {
        use crate::metabolism::weather;
        let at = rsf_physics::v3(pos[0], pos[1], pos[2]);
        match what {
            rsf_io::env::Climate::Fog => weather::fog(&self.world.get(), at),
            rsf_io::env::Climate::Rain => weather::rain(&self.world.get(), at),
            rsf_io::env::Climate::Snow => weather::snow(&self.world.get(), at),
        }
    }

    fn is_outside(&mut self, id: u64, offset: [f32; 3], size: f32, distance: f32) -> bool {
        let world = self.world.get();
        let Some(tf) = self.ents.get(&id).and_then(|&e| world.get::<Transform>(e)) else { return false };
        test_is_outside(&world, tf, offset, size, distance)
    }

    fn splash_candidates(&mut self, _id: u64, eyes: [f32; 3], up: [f32; 3], _players: bool) -> Vec<Splashable> {
        super::splash::candidates(&self.world.get(), eyes, up)
    }

    fn wants_splash(&mut self, t: Splashable, liquid: &str, amount: i32) -> bool {
        super::splash::wants(&self.world.get(), t, liquid, amount)
    }

    fn do_splash(&mut self, t: Splashable, liquid: &str, amount: i32) -> i32 {
        super::splash::splash(&mut self.world.get(), t, liquid, amount)
    }

    // WaterPump.WaterResourceLocation is the pump root (fieldposes.json: zero offset)
    fn water_at(&mut self, id: u64) -> Option<String> {
        let p = self.world.get().get::<Transform>(*self.ents.get(&id)?)?.position;
        let item = crate::liquid::water::type_at(&self.world.get(), rsf_physics::v3(p.x, p.y, p.z))?;
        Some(self.world.get().resource::<crate::truth::ItemDefinitions>().get(item)?.shortname.clone())
    }
}

/// port: WaterCatcher.TestIsOutside — nothing on its mask straight above the offset point.
#[crate::probe::hit]
fn test_is_outside(world: &World, tf: &Transform, offset: [f32; 3], size: f32, distance: f32) -> bool {
    use {crate::math::unity::builtins::euler3 as euler, rsf_physics::math::unity::rotate_native};
    const MASK: i32 = 161_546_513;
    let o = rotate_native(euler(tf.rotation.x, tf.rotation.y, tf.rotation.z), rsf_physics::v3(offset[0], offset[1], offset[2]));
    let origin = rsf_physics::v3(tf.position.x + o.x, tf.position.y + o.y, tf.position.z + o.z);
    let Some(phys) = world.get_resource::<crate::physics::Physics>() else { return true };
    phys.world.spherecast(origin, rsf_physics::v3(0.0, 1.0, 0.0), size, distance, &rsf_physics::QueryFilter::mask(MASK)).is_none()
}

/// The world's random draws lent to the graph (RANDSwitch rolls inside `UpdateFromInput`, the
/// work queues' draws, invoke jitter). Off lockstep the jitter stays on the graph's own stream
/// (`.1`, handed back to `Io::rng`).
struct LentDraws(crate::rand::lend::Lent, rsf_io::rng::UnityRandom);

impl rsf_io::env::Draws for LentDraws {
    fn range_int(&mut self, site: &'static str, min: i32, max: i32) -> i32 {
        crate::rand::range_int(&mut self.0.0, site, min, max)
    }

    fn range(&mut self, site: &'static str, min: f32, max: f32) -> f32 {
        crate::rand::range(&mut self.0.0, site, min, max)
    }

    fn jitter(&mut self, id: u64, name: &str, r: f32) -> f32 {
        let w = &mut self.0.0;
        if !w.contains_resource::<crate::rand::shared::Shared>() {
            return crate::rand::jitter::pinned(w, rsf_io::tick::method(name), id, r).unwrap_or_else(|| self.1.range(-r, r));
        }
        let key = crate::determinism::census::jitter_key(rsf_io::tick::method(name), id);
        crate::rand::keyed_range(w, crate::determinism::census::DO_TICK, &key, -r, r)
    }

    fn lockstep(&self) -> bool {
        self.0.0.contains_resource::<crate::rand::shared::Shared>()
    }

    fn into_any(self: Box<Self>) -> Box<dyn std::any::Any> {
        self
    }
}

/// Lends the world's draws to `io` when it may draw (`always`: a work-queue run; else only with a
/// RANDSwitch to roll); [`return_draws`] after.
/// Detached (swapped in place): the world keeps poisoned stand-ins, so a world draw in an `Env`
/// answer panics as a moved-out lend's would.
pub fn lend_draws(world: &mut World, io: &mut Io, always: bool) {
    if always || io.nodes.any_of(|k| matches!(k, Kind::Rand(_))) {
        io.draws = Some(rsf_io::env::HostDraws(Box::new(LentDraws(crate::rand::lend::lend_detached(world), io.rng))));
    }
}

pub fn return_draws(world: &mut World, io: &mut Io) {
    if let Some(d) = io.draws.take()
        && let Ok(l) = d.0.into_any().downcast::<LentDraws>()
    {
        io.rng = l.1;
        crate::rand::lend::give_back_detached(world, l.0);
    }
}

/// rsf-io's frame (work queues, `ProcessQueue`) with the world as its [`Env`].
pub fn frame(world: &mut World, clock: rsf_io::graph::Clock) {
    let mut s = world.remove_resource::<super::IoState>().unwrap_or_default();
    let ents = std::mem::take(&mut s.ents);
    lend_draws(world, &mut s.io, true);
    plugin_hooks::scope(world, &mut s.io, |io, world| rsf_io::tick::frame(io, &mut ServerEnv { world, ents: &ents }, clock));
    return_draws(world, &mut s.io);
    s.ents = ents;
    world.insert_resource(s);
}

fn health_fraction(world: &World, e: Entity) -> f32 {
    let health = world.get::<crate::combat::hurt::Combat>(e).map_or(0.0, |c| c.health);
    let max = world.get::<Networkable>(e).and_then(|n| world.resource::<crate::truth::Prefabs>().get(n.prefab_id)?.start_health);
    max.filter(|&m| m > 0.0).map_or(1.0, |m| health / m)
}

/// The host state a solar panel or water wheel node reads, before its `ServerInit`.
pub fn host_init(world: &World, e: Entity, kind: &mut Kind) {
    match kind {
        Kind::Solar(s) => {
            s.health_fraction = health_fraction(world, e);
            if let Some(tf) = world.get::<Transform>(e) {
                (s.sampler_forward, s.sampler_position) = solar_sampler(tf);
            }
        }
        Kind::Wheel(w) => {
            // GetWaterInfo: WaterLevel and the river flow map are not ported — a dry wheel
            // (manual power and the ease to 0 are exact; flow power is not)
            w.fetched_water_info = true;
            w.is_in_water = false;
        }
        Kind::Windmill(w) => {
            if let Some(tf) = world.get::<Transform>(e) {
                use {crate::math::unity::builtins::euler3 as euler, rsf_physics::math::unity::rotate_native};
                let p = tf.position;
                let up = rotate_native(euler(tf.rotation.x, tf.rotation.y, tf.rotation.z), rsf_physics::v3(0.0, 1.0, 0.0));
                (w.position, w.up) = ([p.x, p.y, p.z], [up.x, up.y, up.z]);
                w.cached_height = windmill_height(world, e, w.position);
            }
        }
        Kind::Sprinkler(s) => {
            // Eyes.localPosition (0, 0.5, 0), from the io-kinetic vectors
            let (p, q) = crate::entity::bounds::world_frame(world, e);
            let eyes = p + rsf_physics::math::unity::rotate_native(q, rsf_physics::v3(0.0, 0.5, 0.0));
            let up = rsf_physics::math::unity::rotate_native(q, rsf_physics::v3(0.0, 1.0, 0.0));
            (s.eyes, s.up) = ([eyes.x, eyes.y, eyes.z], [up.x, up.y, up.z]);
        }
        _ => {}
    }
}

/// ElectricWindmill.ServerInit's `cachedHeight`: over what a 10 m trace down hits, else the terrain.
fn windmill_height(world: &World, e: Entity, p: [f32; 3]) -> f32 {
    const MASK: i32 = 8_454_144;
    let origin = rsf_physics::v3(p[0], p[1], p[2]);
    let ignore = world.get::<Networkable>(e).map(|n| crate::entity::colliders::owner(n.id));
    let hit = world.get_resource::<crate::physics::Physics>().and_then(|ph| ph.game().trace(origin, rsf_physics::v3(0.0, -1.0, 0.0), 0.0, 10.0, MASK, ignore));
    match hit {
        Some(h) => p[1] - h.point.y,
        None => p[1] - world.resource::<crate::world::WorldInfo>().height.height(p[0], p[2]),
    }
}

/// `sunSampler`'s world forward and position (SolarPanel.Large: see [`SAMPLER_LOCAL`]).
fn solar_sampler(tf: &Transform) -> ([f32; 3], [f32; 3]) {
    use {crate::math::unity::builtins::euler3 as euler, rsf_physics::math::unity::rotate_native};
    let q = euler(tf.rotation.x, tf.rotation.y, tf.rotation.z);
    let ([fx, fy, fz], [ox, oy, oz]) = SAMPLER_LOCAL;
    let f = rotate_native(q, rsf_physics::v3(fx, fy, fz));
    let o = rotate_native(q, rsf_physics::v3(ox, oy, oz));
    ([f.x, f.y, f.z], [tf.position.x + o.x, tf.position.y + o.y, tf.position.z + o.z])
}

/// The large solar panel's `sunSampler` in prefab space (forward, offset), from vanilla's
/// vectors (data/vectors/SolarPanel.SunUpdate.jsonl, panels at yaw 0 and 90).
const SAMPLER_LOCAL: ([f32; 3], [f32; 3]) = ([0.0, 0.0, 1.0], [0.0, 0.0, 0.0]);

/// `f` on the graph with the world as its [`Env`], then `with_io`'s flush.
pub fn with_env(world: &mut World, f: impl FnOnce(&mut Io, &mut dyn Env)) {
    let mut s = world.remove_resource::<super::IoState>().unwrap_or_default();
    let ents = std::mem::take(&mut s.ents);
    s.io.clock = super::clock(world);
    lend_draws(world, &mut s.io, true);
    plugin_hooks::scope(world, &mut s.io, |io, world| f(io, &mut ServerEnv { world, ents: &ents }));
    return_draws(world, &mut s.io);
    s.ents = ents;
    world.insert_resource(s);
    flush_graph(world);
}

// non-generic: with_io's host invokes call with_env, so a generic closure here recurses forever
fn flush_graph(world: &mut World) {
    super::with_io(world, |_| {});
}

crate::probe::inventory::submit! {
    crate::watch::Static {
        path: rsf_io::vector::queues::PATH,
        read: |w| w.get_resource::<super::IoState>().map_or(crate::probe::V::Null, |s| crate::probe::V::Json(rsf_io::vector::queues::read(&s.io))),
        set: Some(|w, v| rsf_io::vector::queues::set(&mut w.get_resource_or_init::<super::IoState>().io, v)),
    }
}
