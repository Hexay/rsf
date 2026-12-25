//! One livestock animal's host: the shared animal host (agent, montages, draws: `brain::host`)
//! plus the `LivestockAnimal` owner's state, its FSM fields and state bodies. It answers the FSM
//! (`fsm::Host`), the leaves (leaves.rs, env_*.rs) and reads the world through [`WorldRef`].

use bevy_ecs::prelude::*;
use rsf_ai::fsm::{self, StateId, Status};
use rsf_ai::livestock::Livestock;
use rsf_ai::livestock_fsm::graph::{Kind, Leaf};
use rsf_ai::livestock_fsm::{self as lf, Handles, Mind};

use super::super::host::Host;
use super::bodies::{Bodies, Method};

/// The world for one tick: the stored `Fsm<Ls>` can't carry a borrow's lifetime.
pub(crate) struct WorldRef(*const World);

impl WorldRef {
    pub fn none() -> Self {
        Self(std::ptr::null())
    }

    pub fn get(&self) -> &World {
        assert!(!self.0.is_null(), "livestock host: world read outside its tick");
        // SAFETY: set by `Ls::begin` from a `&World` the caller holds until `Ls::end` clears it (mod.rs `tick_one`)
        unsafe { &*self.0 }
    }
}

pub(crate) struct Ls {
    pub h: Host,
    pub b: Option<Box<Bodies>>,
    pub mind: Mind,
    pub own: Livestock,
    /// The owner's entity flags as ours' FSM set them (shadow: never the world's).
    pub flags: u32,
    pub flag_changes: Vec<(u32, bool)>,
    pub id: u64,
    pub entity: Entity,
    pub prefab_id: u32,
    /// The frame's livestock as the herd code sees them (mod.rs `herd`).
    pub herd: Vec<rsf_ai::livestock::herd::Mate>,
    pub bodies: Vec<super::herd::Body>,
    /// `BaseEntity.bounds` (center, extents).
    pub bounds: ([f32; 3], [f32; 3]),
    pub handles: Handles,
    pub cur: Option<StateId>,
    /// State names by id (`entered` gets a name).
    pub names: Vec<String>,
    /// Pin: vanilla's async navmesh build finishing (no save holds it; records.rs).
    pub nav_ready_at: f64,
    /// States entered this tick, `Time.time`.
    pub entered: Vec<(String, f64)>,
    /// `RegisterGraze` positions this tick (graze.rs).
    pub grazes: Vec<rsf_ai::math::V3>,
    /// `ConsumeFromBarrel` calls this tick: container, `WaterForADrink`.
    pub drinks: Vec<(u64, i32)>,
    /// Leaves and bodies reached that ours doesn't answer (the trace lists them).
    pub unported: Vec<String>,
    /// `State_PlayAnimation`'s montage while a body runs it (base_env.rs).
    pub anim: Option<rsf_ai::animal::env::MontageId>,
    /// The last hit's `HitInfo`: the trigger's `FSMPayload.hitInfo` (the shadow's payload is `()`).
    pub hit: Option<rsf_ai::livestock_fsm::Hit>,
    /// The world's familiarity as of `lend`, credited by this tick's AddFamiliarity calls so its
    /// later TrustOf reads see them; `credits` (user, seconds, `Time.time`) replay them on the world.
    pub fam: crate::livestock::familiarity::Familiarity,
    pub credits: Vec<(u64, f32, f32)>,
    /// `HomeTc` as TryAdoptHome set it this tick.
    pub adopted: Option<u64>,
    /// Mate calls from the sense tick's OnPlayerSensed (TryDefendSensedPlayer), run after the tick.
    pub sensed_calls: Vec<super::defence::MateCall>,
    /// The shadow's `Ai` for sense facts when the world has none (mod.rs `Shadow::ai`).
    pub ai: Option<std::sync::Arc<super::super::Ai>>,
    pub w: WorldRef,
}

impl Ls {
    pub fn begin(&mut self, world: &World) {
        self.w = WorldRef(world);
    }

    pub fn end(&mut self) {
        self.w = WorldRef::none();
    }

    pub fn world(&self) -> &World {
        self.w.get()
    }

    /// A reached leaf or body ours answers with a placeholder: recorded for the trace.
    pub fn unported(&mut self, what: &str) {
        if !self.unported.iter().any(|u| u == what) {
            self.unported.push(what.to_owned());
        }
    }

    /// [`Self::unported`], answering `v` (vanilla's no-op/false).
    pub fn na<T>(&mut self, what: &str, v: T) -> T {
        self.unported(what);
        v
    }

    pub fn take_anim(&mut self) -> Option<rsf_ai::animal::env::MontageId> {
        self.anim.take()
    }

    pub fn put_anim(&mut self, a: Option<rsf_ai::animal::env::MontageId>) {
        self.anim = a;
    }

    pub fn time(&self) -> f32 {
        self.h.now as f32
    }

    /// The navmesh-ready pin is a recorded f32 `Time.time`: compared as vanilla's f32, not our f64.
    pub fn nav_ready(&self) -> bool {
        self.time() >= self.nav_ready_at as f32
    }

    pub fn is(&self, k: Kind) -> bool {
        self.cur.is_some_and(|c| c == self.kind_id(k))
    }

    /// The (first) state of kind `k`.
    pub fn kind_id(&self, k: Kind) -> StateId {
        let i = lf::graph::state_fields().position(|(x, _)| x == k).unwrap_or(0);
        StateId(i as u16)
    }

    fn body(&mut self, kind: Kind, m: Method, dt: f32) -> Status {
        let Some(mut b) = self.b.take() else { return Status::NONE };
        let s = b.run(self, kind, m, dt);
        self.b = Some(b);
        s.unwrap_or_else(|| {
            self.unported(&m.label(kind));
            Status::NONE
        })
    }
}

impl fsm::Host for Ls {
    type State = Kind;
    type Leaf = Leaf;
    type Payload = ();

    fn now(&self) -> f64 {
        self.h.now
    }

    fn value(&mut self, site: &'static str) -> f32 {
        fsm::Host::value(&mut self.h, site)
    }

    fn should_refresh_fast(&mut self) -> bool {
        fsm::Host::should_refresh_fast(&mut self.h)
    }

    fn on_ticked(&mut self, dt: f32) {
        let (cur, h) = (self.cur, self.handles);
        lf::on_ticked(self, cur, &h, dt);
    }

    fn enter(&mut self, _name: &str, s: &mut Kind, _p: &()) -> Status {
        self.body(*s, Method::Enter, 0.0)
    }

    fn update(&mut self, _name: &str, s: &mut Kind, dt: f32) -> Status {
        self.body(*s, Method::Update, dt)
    }

    fn exit(&mut self, _name: &str, s: &mut Kind) {
        self.body(*s, Method::Exit, 0.0);
    }

    fn eval(&mut self, leaf: &mut Leaf, _p: &mut ()) -> bool {
        super::leaves::eval(self, leaf)
    }

    fn leaf_class(leaf: &Leaf) -> &'static str {
        leaf.class()
    }

    fn leaf_enter(&mut self, leaf: &mut Leaf) {
        super::leaves::enter(self, leaf);
    }

    fn leaf_taken(&mut self, leaf: &mut Leaf) {
        super::leaves::taken(self, leaf);
    }

    fn redirect(&mut self, to: StateId) -> StateId {
        let (cur, h, mut m) = (self.cur, self.handles, self.mind);
        let r = lf::redirect_state_change(self, &mut m, cur, &h, to);
        self.mind = m;
        r
    }

    fn entered(&mut self, name: &str) {
        self.cur = self.names.iter().position(|n| n == name).map(|i| StateId(i as u16));
        self.entered.push((name.to_owned(), self.h.now));
    }
}
