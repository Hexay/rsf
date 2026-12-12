//! The hit reactions' fields (hurt.rs triggers them) and the TurnAndRun body.

use rsf_ai::animal::env::{AnimalEnv, MontageId};
use rsf_ai::fsm::Status;
use rsf_ai::livestock_fsm::BaseStateEnv;
use rsf_ai::livestock_fsm::reactions::{LivestockHurt, TurnAndRun};

use super::bodies::Method;
use super::host::Ls;
use super::prefab::LsPrefab;

pub struct Reactions {
    pub hurt: LivestockHurt,
    pub turn: TurnAndRun,
    /// `wouldRunFromAHitTransition.bullStandsGroundAbove`.
    pub bull_stands_ground_above: f32,
    /// `hurt.StaggerRatio`.
    pub stagger_ratio: f32,
    /// TurnAndRun's `animState`.
    anim: Option<MontageId>,
}

impl Reactions {
    pub fn new(p: &LsPrefab) -> Self {
        let (h, t) = (LivestockHurt::default(), TurnAndRun::default());
        Self {
            hurt: LivestockHurt {
                stand_knockdown: p.root_motion("hurt.StandKnockdown"),
                canter_knockdown: p.root_motion("hurt.CanterKnockdown"),
                canter_from: p.int("hurt.canterFrom").unwrap_or(h.canter_from),
                weak_hit_additive: p.clip("hurt.WeakHitAdditive"),
            },
            turn: TurnAndRun {
                turn_left: p.root_motion("turnAndRun.TurnLeft"),
                turn_right: p.root_motion("turnAndRun.TurnRight"),
                turn_about: p.root_motion("turnAndRun.TurnAbout"),
                max_speed_to_turn: p.f("turnAndRun.maxSpeedToTurn").unwrap_or(t.max_speed_to_turn),
                frontal_dot: p.f("turnAndRun.frontalDot").unwrap_or(t.frontal_dot),
                animation: None,
            },
            bull_stands_ground_above: p.f("wouldRunFromAHitTransition.bullStandsGroundAbove").unwrap_or(0.8),
            stagger_ratio: p.f("hurt.StaggerRatio").unwrap_or(0.5),
            anim: None,
        }
    }

    /// `State_TurnAndRun` over `State_PlayAnimationRM`: the trigger's hit picks the turn.
    pub fn turn_and_run(&mut self, env: &mut Ls, m: Method, dt: f32) -> Status {
        match m {
            Method::Enter => {
                let hit = env.hit.take();
                let s = self.turn.enter(env, hit.as_ref());
                if self.turn.animation.as_ref().is_some_and(|c| c.length == 0.0) {
                    env.unported("RootMotionData length (truth records the name only)");
                }
                self.anim = env.take_anim();
                s
            }
            Method::Update => {
                env.put_anim(self.anim);
                let s = env.play_animation_update(dt);
                self.anim = env.take_anim();
                s
            }
            Method::Exit => {
                if let Some(a) = self.anim.take() {
                    env.stop_montage(a, true);
                }
                Status::NONE
            }
        }
    }
}
