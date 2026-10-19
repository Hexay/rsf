//! The action steps: aim, hold, swing, use, drop, inventory (through `crate::play::act`).

use super::Autopilot;
use super::script::Step;
use crate::play::act::{Act, Swing};
use crate::player::LocalPlayer;
use bevy::prelude::*;
use rsf_client::Action;
use rsf_client::inventory::{BELT, MAIN};
use rsf_physics::{Vec3 as UVec3, v3};

/// Gives up on a `swing` step that has not finished in this long.
const SWING_TIMEOUT: f32 = 30.0;
/// After a teleport: the server's ForcePosition and the re-seeded prediction.
const TELEPORT_SETTLE: f32 = 2.0;

fn look_at(lp: &mut LocalPlayer, feet: UVec3, p: UVec3) {
    let d = p - (feet + v3(0.0, lp.eye_height(), 0.0));
    lp.yaw = d.x.atan2(d.z).to_degrees().rem_euclid(360.0);
    lp.pitch = (-d.y).atan2(d.x.hypot(d.z)).to_degrees();
}

pub fn run_play_step(
    ap: &mut Autopilot,
    act: &mut Act,
    lp: &mut LocalPlayer,
    step: &Step,
    (t, elapsed, first): (f32, f32, bool),
    feet: UVec3,
) {
    let entity_pos = |id: u64| act.feed.cache.get(id).map(|e| v3(e.pos.x, e.pos.y, e.pos.z));
    match *step {
        Step::Aim(p) => {
            look_at(lp, feet, v3(p[0], p[1], p[2]));
            ap.report(format!("aim {p:?}: yaw {:.1} pitch {:.1}", lp.yaw, lp.pitch));
        }
        Step::AimAt { id, lift } => match entity_pos(id) {
            Some(p) => {
                look_at(lp, feet, p + v3(0.0, lift, 0.0));
                ap.report(format!("aimat {id}: yaw {:.1} pitch {:.1}", lp.yaw, lp.pitch));
            }
            None => ap.report(format!("aimat {id}: not in view")),
        },
        Step::Approach { id, metres } => {
            if first {
                let Some(p) = entity_pos(id) else {
                    ap.report(format!("approach {id}: not in view"));
                    return ap.next(t, feet);
                };
                let mut d = feet - p;
                d.y = 0.0;
                let d = d.normalize_or_zero();
                let to = p + d * metres + v3(0.0, 0.2, 0.0);
                act.send(Action::Console(format!(
                    "global.teleportpos {},{},{}",
                    to.x, to.y, to.z
                )));
                ap.report(format!("approach {id}: teleport to {to:?}"));
            }
            if elapsed < TELEPORT_SETTLE {
                return;
            }
        }
        Step::Hold(0) => {
            act.hold(0);
            ap.report("holster".into());
        }
        Step::Hold(n) => match act.belt_item(n - 1) {
            Some((item, _)) => {
                act.hold(item);
                ap.report(format!("hold belt {n}: {}", item_name(act, item)));
            }
            None => ap.report(format!("hold belt {n}: empty")),
        },
        Step::Swing(n) => {
            match act.swing() {
                Swing::Hit(id) => {
                    ap.swings += 1;
                    ap.report(format!("swing {}/{n}: hit {id}", ap.swings));
                }
                Swing::Air => {
                    ap.swings += 1;
                    ap.report(format!("swing {}/{n}: air", ap.swings));
                }
                Swing::Cooling => {}
                Swing::NoMelee => {
                    ap.report("swing: no melee tool held".into());
                    return ap.next(t, feet);
                }
            }
            if ap.swings < n && elapsed < SWING_TIMEOUT {
                return;
            }
        }
        Step::Use => match act.use_it() {
            Some((id, u)) => ap.report(format!("use: {} {id}", u.verb())),
            None => ap.report("use: nothing in reach".into()),
        },
        Step::Drop(n) => match act.belt_item(n - 1) {
            Some((item, amount)) => {
                act.send(Action::Drop { item, amount });
                ap.report(format!("drop belt {n}: {} x{amount}", item_name(act, item)));
            }
            None => ap.report(format!("drop belt {n}: empty")),
        },
        Step::Inventory => {
            for (title, ty) in [("belt", BELT), ("main", MAIN)] {
                let items: Vec<String> = act
                    .feed
                    .state
                    .inventory
                    .containers[ty]
                    .iter()
                    .flat_map(|c| &c.contents)
                    .map(|i| format!("{}:{} x{}", i.slot, act.items.name(i.itemid), i.amount))
                    .collect();
                ap.report(format!("inventory {title}: [{}]", items.join(", ")));
            }
        }
        _ => return,
    }
    ap.next(t, feet);
}

fn item_name(act: &Act, uid: u64) -> String {
    act.feed
        .state
        .inventory
        .find(uid)
        .map_or_else(|| uid.to_string(), |i| act.items.name(i.itemid))
}
