//! The sky as vanilla's TOD_Sky computes it, driven by the client install's data
//! (`rsf_assets::sky`): clock (EnvSync, fidelity scenes or `--time`), weather (replicated
//! `weather.*` convars over the Climate preset schedule), sun/moon, colours, the scattering dome.
//! Lights, ambient, reflections and post are applied by `crate::lighting`. docs/client/SKY.md.

pub mod celestial;
pub mod climate;
pub mod clock;
pub mod cloud_composite;
#[cfg(feature = "clouds")]
pub mod clouds;
pub mod dome;
pub mod envmap;
pub mod scatter;
pub mod state;
pub mod weather;

use crate::assets::AssetDb;
use crate::fidelity_mode::sun::{SceneWeather, SunClock};
use crate::net::entities::EntityFeed;
use crate::terrain::WorldMap;
use bevy::prelude::*;
use bevy::transform::TransformSystems;
use clock::SkyClock;
use rsf_assets::sky::SkyData;
use state::SkyFrame;
use std::collections::HashMap;
use std::sync::Arc;

/// Command-line sky settings.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct SkyOptions {
    /// World.Seed (the weather schedule); the map's seed.
    pub seed: u32,
    /// `--time <hours>`: fixed hour of day (on the scenes' 2024-06-01) until a server clock arrives.
    pub time: Option<f32>,
    /// Volumetric clouds (`--no-clouds` turns them off; needs the `clouds` feature).
    pub clouds: bool,
}

/// The world seed in a `proceduralmap.<size>.<seed>.<protocol>.map` file name.
pub fn map_seed(path: &std::path::Path) -> Option<u32> {
    let name = path.file_name()?.to_str()?;
    name.strip_prefix("proceduralmap.")?
        .split('.')
        .nth(1)?
        .parse()
        .ok()
}

#[derive(Resource, Clone)]
pub struct SkyAssets(pub Arc<SkyData>);

/// The sky evaluated for this frame.
#[derive(Resource, Clone)]
pub struct SkyNow {
    pub frame: SkyFrame,
    pub sun_mesh_size: f32,
}

#[derive(Resource)]
struct SkyState {
    opts: SkyOptions,
    /// EnvSync messages applied; the clock runs on TOD_Time's curve and eases toward the latest
    /// (`pending`, fidelity::client_clock).
    synced: u64,
    pending: fidelity::client_clock::PendingSync,
}

pub struct SkyPlugin(pub SkyOptions);

impl Plugin for SkyPlugin {
    fn build(&self, app: &mut App) {
        dome::insert_sky_shader(&mut app.world_mut().resource_mut::<Assets<Shader>>());
        cloud_composite::insert_composite_shader(&mut app.world_mut().resource_mut::<Assets<Shader>>());
        #[cfg(feature = "clouds")]
        if self.0.clouds {
            app.add_plugins(clouds::CloudsPlugin { seed: self.0.seed });
        }
        let (y, m, d) = (2024, 6, 1);
        app.add_plugins(MaterialPlugin::<dome::SkyMaterial>::default())
            .insert_resource(SkyClock::from_date(y, m, d, self.0.time.unwrap_or(12.0)))
            .insert_resource(SkyState {
                opts: self.0,
                synced: 0,
                pending: Default::default(),
            })
            .add_systems(Startup, (load_sky, dome::spawn_dome))
            .add_systems(
                Update,
                (advance_clock, evaluate_sky, dome::update_material).chain(),
            )
            .add_systems(
                PostUpdate,
                dome::follow_camera.before(TransformSystems::Propagate),
            );
    }
}

fn load_sky(mut commands: Commands, db: Res<AssetDb>) {
    match rsf_assets::sky::load(db.res) {
        Ok(data) => {
            info!(
                "sky: TOD lat {} lon {}, {} weather presets, {} post volumes",
                data.tod.latitude,
                data.tod.longitude,
                data.presets.len(),
                data.volumes.len()
            );
            let curve = data.time.as_ref().map(|t| t.samples());
            if curve.is_some_and(|c| c.iter().zip(fidelity::client_clock::CLIENT_TIME_CURVE).any(|(a, b)| (a - b).abs() > 1e-3)) {
                warn!("sky: this install's TOD_Time curve {curve:?} differs from fidelity::client_clock's; the director's sync lead is off");
            }
            commands.insert_resource(SkyAssets(Arc::new(data)));
        }
        Err(e) => warn!("sky: no TOD data ({e}); sky and lighting stay at their defaults"),
    }
}

fn advance_clock(
    time: Res<Time<Real>>,
    sky: Option<Res<SkyAssets>>,
    feed: Option<Res<EntityFeed>>,
    fidelity: Option<Res<SunClock>>,
    mut st: ResMut<SkyState>,
    mut clock: ResMut<SkyClock>,
) {
    if let Some((b, n)) = feed.as_ref().and_then(|f| Some((f.env_date?, f.env_syncs))) {
        // port: EnvSync.Load / EnvSync.Update
        if st.synced != n {
            st.synced = n;
            st.pending.0 = fidelity::clock::seconds_between(b, clock.ticks);
        }
        use fidelity::client_clock::{CLIENT_DAY_LENGTH_MINUTES, CLIENT_TIME_CURVE, curve_step, linear_rate};
        let tod = sky.as_ref().and_then(|s| s.0.time.as_ref()).filter(|t| t.progress_time && t.day_length_minutes > 0.0);
        let minutes = tod.map_or(CLIENT_DAY_LENGTH_MINUTES, |t| f64::from(t.day_length_minutes));
        let identity = std::array::from_fn(|i| i as f32);
        let curve = tod.map_or(CLIENT_TIME_CURVE, |t| if t.use_time_curve { t.samples() } else { identity });
        let dt = f64::from(time.delta_secs());
        let synced = st.pending.step(dt) / 3600.0;
        let progressed = curve_step(&curve, f64::from(clock.date().3), dt * linear_rate(minutes) / 3600.0);
        clock.advance_hours(synced + progressed);
        return;
    }
    if let Some(f) = fidelity.filter(|f| f.is_changed()) {
        let (y, _, _, _) = clock.date();
        let mut c = SkyClock::from_date(y, 1, 1, f.hours);
        c.advance_hours(24.0 * f64::from(f.day_of_year.saturating_sub(1)));
        *clock = c;
    }
}

#[expect(clippy::too_many_arguments, reason = "per-frame system with many inputs")]
fn evaluate_sky(
    mut commands: Commands,
    sky: Option<Res<SkyAssets>>,
    clock: Res<SkyClock>,
    feed: Option<Res<EntityFeed>>,
    scene_weather: Option<Res<SceneWeather>>,
    (st, replay): (Res<SkyState>, Option<Res<crate::fidelity_mode::capture_replay::Replay>>),
    now: Option<ResMut<SkyNow>>,
    (map, camera): (Option<Res<WorldMap>>, Query<&GlobalTransform, With<Camera3d>>),
    (time, fidelity, mut eased): (Res<Time>, Option<Res<SunClock>>, Local<Option<f32>>),
) {
    let Some(sky) = sky else { return };
    let empty = HashMap::new();
    let vars = match (&feed, &scene_weather) {
        (Some(f), _) => &f.convars,
        (None, Some(w)) => &w.0,
        (None, None) => &empty,
    };
    let fog_floor = sky.0.climate.as_ref().map_or(0.0, |c| {
        let tod = &sky.0.tod;
        let date = clock.date();
        let cel = celestial::compute(tod.latitude, tod.longitude, tod.utc, date, tod.moon.position == 1);
        let biome = match (&map, camera.single()) {
            (Some(m), Ok(t)) => {
                let p = crate::convert::position(t.translation().to_array());
                crate::biome_switch::biome_max_type(&m.map, p[0], p[2])
            }
            _ => 2,
        };
        climate::fog_floor(c, biome, &cel, date.3)
    });
    // A fidelity scene is a fresh load: snap, so offline frames don't depend on the scene order.
    let snap = fidelity.is_some_and(|f| f.is_changed());
    let fog_floor = climate::ease_floor(*eased, fog_floor, time.delta_secs(), snap);
    *eased = Some(fog_floor);
    let w = weather::current(&sky.0.tod, &sky.0.presets, clock.ticks, st.opts.seed, vars, fog_floor);
    let mut frame = state::evaluate(&sky.0.tod, clock.date(), &w);
    crate::fidelity_mode::capture_replay::override_sky(replay.as_deref(), &mut frame);
    let next = SkyNow {
        frame,
        sun_mesh_size: sky.0.tod.sun.mesh_size,
    };
    match now {
        Some(mut n) if n.frame != next.frame => *n = next,
        Some(_) => {}
        None => commands.insert_resource(next),
    }
}
