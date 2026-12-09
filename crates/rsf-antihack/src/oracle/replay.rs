//! Offline replay: feeds a trace's ticks and batches through the port and compares each receipt,
//! finalize, terrain check and kick with vanilla's.

use rsf_physics::PhysicsWorld;
use rsf_physics::game::GamePhysics;

use super::report::{Category, Mismatch, Report, Stage};
use super::trace::{Event, Fin, Recv, Vio, vec};
use crate::env::MoveContext;
use crate::path::TickPath;
use crate::state::{AntiHackState, AntiHackType, FlyState, NoclipState, PlayerState, SpeedState};
use crate::terrain::test_inside_terrain;
use crate::{Config, OceanOnly, PositionChange, Receipt, TickInput};

#[derive(Clone, Copy, Debug, Default)]
pub struct Options {
    /// Load vanilla's AntiHack state before every finalize (isolates per-frame logic).
    pub resync: bool,
}

/// `BasePlayer.IsCrawling(PlayerFlags)`: wounded (PlayerFlags.Wounded = 64).
const WOUNDED: i64 = 64;

fn restore(
    st: &mut AntiHackState,
    ps: &[super::trace::B; 7],
    nc: &[super::trace::B; 2],
    sp: &[super::trace::B; 4],
    fl: &[super::trace::B; 9],
) {
    st.player = PlayerState {
        violation_level: ps[0].0,
        last_violation_time: ps[1].0,
        last_movement_violation_time: ps[2].0,
        last_admin_cheat_time: ps[3].0,
        tick_distance_pausetime: ps[4].0,
        unparent_time: ps[5].0,
        last_violation_type: AntiHackType::from_i32(ps[6].0 as i32), // as-ok: decodes a recorded enum
    };
    st.noclip = NoclipState {
        vehicle_pause_time: nc[0].0,
        force_cast_time: nc[1].0,
    };
    st.speed = SpeedState {
        pause_time: sp[0].0,
        extra_speed_time: sp[1].0,
        distance: sp[2].0,
        extra_speed: sp[3].0,
    };
    st.fly = FlyState {
        last_grounded_position: rsf_physics::v3(fl[0].0, fl[1].0, fl[2].0),
        pause_time: fl[3].0,
        vertical_distance: fl[4].0,
        horizontal_distance: fl[5].0,
        last_in_air_time: fl[6].0,
        is_in_air: fl[7].0 != 0.0,
        is_on_player: fl[8].0 != 0.0,
    };
}

/// `[swim, ladder, water factor]` the checks saw. Without `vs` (older taps): the previous
/// finalize's re-cache, which is where this frame's ServerCachePlayerInfo evaluated them.
fn validated_state(f: &Fin, prev: Option<[f32; 3]>) -> [f32; 3] {
    match (&f.vs, prev) {
        (Some(v), _) => [v[0].0, v[1].0, v[2].0],
        (None, Some(p)) => p,
        (None, None) => [f32::from(f.swim), f32::from(f.lad), f.cs[0].0],
    }
}

fn context(f: &Fin, vs: [f32; 3]) -> MoveContext {
    MoveContext {
        model_flags: f.ms,
        ducking: f.duck.0,
        swimming: vs[0] != 0.0,
        on_ladder: vs[1] != 0.0,
        crawling: f.pf & WOUNDED != 0,
        water_factor: vs[2],
        clothing_move_speed_reduction: f.cs[1].0,
        clothing_water_speed_bonus: f.cs[2].0,
        weapon_move_speed_scale: f.cs[3].0,
        modifiers_movement_multiplier: f.cs[4].0,
        drag: f.cs[5].0,
        raw_tick_count: f.rtc,
        mounted: f.mnt != 0,
        has_parent: f.parent != 0,
        who: crate::Subject::default(),
        connected: true,
    }
}

struct Run<'a> {
    cfg: Config,
    game: GamePhysics<'a>,
    opts: Options,
    state: Option<AntiHackState>,
    label: String,
    seq: i64,
    vios: Vec<Vio>,
    /// The last finalize's re-cached `[swim, ladder, water factor]`.
    recached: Option<[f32; 3]>,
    report: Report,
}

impl Run<'_> {
    fn mismatch(&mut self, stage: Stage, f: u64, category: Category, ours: String, theirs: String) {
        self.report.add(Mismatch {
            stage,
            frame: f,
            seq: self.seq,
            label: self.label.clone(),
            category,
            ours,
            theirs,
        });
    }

    fn recv(&mut self, r: &Recv) {
        self.seq = r.seq;
        if r.reach == 0 || r.sleep != 0 || r.dead != 0 {
            return;
        }
        let st = self
            .state
            .get_or_insert_with(|| AntiHackState::new(vec(&r.end)));
        st.dt = r.dt.0;
        if self.opts.resync {
            st.player.tick_distance_pausetime = r.ps[0].0;
            st.fly.last_in_air_time = r.ps[1].0;
            st.fly.is_in_air = r.ps[2].0 != 0.0;
        }
        if st.path.end() != vec(&r.end) {
            st.path = TickPath::new(vec(&r.end));
        }
        let mut tick = TickInput::at(vec(&r.pos));
        tick.eye_pos = vec(&r.eye);
        tick.parent_matches = r.par == 0;
        tick.stalled = r.stall != 0;
        let ours = st.receive_tick(&self.cfg, &tick, r.t.0) == Receipt::Added;
        self.report.receipts += 1;
        if ours != (r.add != 0) {
            let d = crate::path::distance(vec(&r.pos), vec(&r.end));
            self.mismatch(
                Stage::Receipt,
                r.f,
                Category::Logic("tick distance"),
                format!("added={ours}"),
                format!("added={} d={d:.3}", r.add != 0),
            );
        }
    }

    fn fin(&mut self, f: &Fin) {
        let vios: Vec<Vio> = std::mem::take(&mut self.vios);
        let pts: Vec<_> = f.pts.iter().map(vec).collect();
        let mut st = self
            .state
            .take()
            .unwrap_or_else(|| AntiHackState::new(pts[0]));
        if self.opts.resync
            && let (Some(ps), Some(nc), Some(sp), Some(fl)) =
                (&f.pre_ps, &f.pre_nc, &f.pre_sp, &f.pre_fl)
        {
            restore(&mut st, ps, nc, sp, fl);
        }
        st.path = TickPath::from_points(&pts);
        st.dt = f.dt.0;
        let ctx = context(f, validated_state(f, self.recached));
        self.recached = Some([f32::from(f.swim), f32::from(f.lad), f.cs[0].0]);
        let out = st.finalize(&self.cfg, &self.game, &OceanOnly, &ctx, vec(&f.lp), f.t.0);
        let ours_kind = out.violations.first().map(|v| v.kind);
        let theirs = vios.iter().find(|v| {
            matches!(
                AntiHackType::from_i32(v.kind),
                AntiHackType::NoClip | AntiHackType::SpeedHack | AntiHackType::FlyHack
            )
        });
        let theirs_kind = theirs.map(|v| AntiHackType::from_i32(v.kind));
        let chg = match f.chg {
            1 => PositionChange::Valid,
            2 => PositionChange::Invalid,
            _ => PositionChange::Same,
        };
        if pts.len() > 1 {
            self.report.moved += 1;
        }
        let key = match theirs_kind {
            Some(k) => format!("{chg:?}/{k:?}"),
            None => format!("{chg:?}"),
        };
        *self.report.verdicts.entry(key).or_default() += 1;
        self.report.frames += 1;
        let rewound = out
            .forces
            .iter()
            .any(|x| x.rpc == crate::ForceRpc::PositionTo);
        // The rewind zeroes the level the FlyHack violation just raised (AntiHack.cs:908); `tp`
        // alone misses a rewind onto the position the player already holds.
        let vanilla_rewound = chg == PositionChange::Invalid
            && theirs_kind == Some(AntiHackType::FlyHack)
            && theirs.is_some_and(|v| v.lvl.0 > 0.0)
            && f.ps[0].0 == 0.0;
        if out.change == chg && ours_kind == theirs_kind && rewound == vanilla_rewound {
            self.report.agree += 1;
        } else {
            let collider = theirs.map(|v| v.col.clone()).unwrap_or_default();
            let category = Category::classify(
                ours_kind,
                theirs_kind,
                &collider,
                rewound != vanilla_rewound,
            );
            let ours = format!("{:?} {:?} rewind={rewound}", out.change, ours_kind);
            let theirs = format!("{chg:?} {theirs_kind:?} rewind={vanilla_rewound} {collider}");
            self.mismatch(Stage::Finalize, f.f, category, ours, theirs);
        }
        self.report.drift(&st, f);
        if let Some(kick) = st.enforce(&self.cfg) {
            self.report.kicks_ours.push((f.f, kick.reason()));
            st.player.violation_level = 0.0;
        }
        self.state = Some(st);
    }

    fn terrain(&mut self, t: &super::trace::Ter) {
        let ours = test_inside_terrain(&self.cfg, self.game.world, &OceanOnly, vec(&t.pos)).is_some();
        self.report.terrain += 1;
        if ours != (t.inside != 0) {
            self.mismatch(
                Stage::Terrain,
                t.f,
                Category::Physics("terrain height".into()),
                format!("inside={ours}"),
                format!("inside={}", t.inside != 0),
            );
        }
    }
}

/// Replays `events` over `world` with `cfg` (normally the trace header's convars).
pub fn replay(events: &[Event], world: &PhysicsWorld, cfg: Config, opts: Options) -> Report {
    let mut run = Run {
        cfg,
        game: GamePhysics::new(world),
        opts,
        state: None,
        label: String::new(),
        seq: -1,
        vios: Vec::new(),
        recached: None,
        report: Report::default(),
    };
    for e in events {
        match e {
            Event::Mark { label, .. } => label.clone_into(&mut run.label),
            Event::Recv(r) => run.recv(r),
            Event::Vio(v) => run.vios.push(v.clone()),
            Event::Fin(f) => run.fin(f),
            Event::Ter(t) => run.terrain(t),
            Event::Kick { f, reason, .. } => run.report.kicks_vanilla.push((*f, reason.clone())),
            _ => {}
        }
    }
    run.report
}

/// The trace header's convars over the defaults; `AH_CONVAR_<name>=<value>` env overrides win
/// (A/B threshold experiments, tools/antihack/hyp.sh).
pub fn config_for(events: &[Event]) -> (Config, Vec<String>) {
    let mut cfg = Config::default();
    let mut notes = Vec::new();
    if let Some(Event::Header { convars, .. }) =
        events.iter().find(|e| matches!(e, Event::Header { .. }))
    {
        notes.extend(
            cfg.apply(|k| convars.get(k).cloned())
                .into_iter()
                .map(|b| format!("unparsed {b}")),
        );
    }
    notes.extend(
        cfg.apply(|k| {
            let name = k
                .trim_start_matches("antihack.")
                .trim_start_matches("player.");
            std::env::var(format!("AH_CONVAR_{name}")).ok()
        })
        .into_iter()
        .map(|b| format!("unparsed env {b}")),
    );
    (cfg, notes)
}
