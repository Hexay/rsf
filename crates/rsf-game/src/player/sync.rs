//! Reconciliation with the server and the pose the live session ticks out.
//!
//! The client is movement-authoritative (vanilla's model): the server only accepts or corrects.
//! So the prediction is (re)seeded from the server's position when our player wakes (spawn,
//! respawn: both start asleep), every `ForcePositionTo*` replaces it, and otherwise the server's
//! echo is only compared (`track`), never blended in. `ForceViewAnglesTo` sets the view once
//! awake (a pending one waits through sleep).

use super::LocalPlayer;
use super::movement::Body;
use crate::assets::AssetDb;
use crate::net::LiveSession;
use crate::net::entities::EntityFeed;
use crate::net::live::Pose;
use bevy::prelude::*;
use rsf_client::movement::buttons;
use rsf_client::world::player_flags::{RECEIVING_SNAPSHOT, SLEEPING};
use rsf_physics::v3;

/// Places, re-seeds or corrects the prediction from the feed.
pub fn sync_with_server(
    mut feed: ResMut<EntityFeed>,
    mut lp: ResMut<LocalPlayer>,
    db: Res<AssetDb>,
) {
    let Some(own) = feed.own_entity().cloned() else {
        return;
    };
    let flags = own.player.as_ref().map_or(0, |p| p.flags);
    let server = v3(own.pos.x, own.pos.y, own.pos.z);
    if flags & (SLEEPING | RECEIVING_SNAPSHOT) != 0 {
        if lp.body.take().is_some() {
            info!("own player asleep at {server:?}; prediction paused until it wakes");
        }
        lp.corrections_applied = feed.correction_count;
        feed.corrections.clear();
        return;
    }
    if lp.body.is_none() {
        info!("own player awake at {server:?}, yaw {:.1}", own.rot.y);
        lp.body = Some(Body::at(server));
        lp.yaw = own.rot.y;
        lp.pitch = 0.0;
        lp.corrections_applied = feed.correction_count;
        feed.corrections.clear();
        return;
    }
    let pending = std::mem::take(&mut feed.corrections);
    if let (Some(to), Some(body)) = (pending.last(), lp.body.as_mut()) {
        warn!(
            "server corrected us from {:?} to {to:?} ({} pending); nearest entity: {}",
            body.feet,
            pending.len(),
            nearest_entity(&feed, &db, body.feet)
        );
        *body = Body {
            grounded: false,
            ..Body::at(v3(to.x, to.y, to.z))
        };
    }
    lp.corrections_applied = feed.correction_count;
    if let Some(f) = feed.forced_view.take() {
        (lp.yaw, lp.pitch) = fidelity::angles::yaw_pitch([f.x, f.y, f.z]);
        info!("server set view to yaw {:.1} pitch {:.1}", lp.yaw, lp.pitch);
    }
}

/// The closest non-player network entity to `at` (within 4 m), for correction logs: server-side
/// colliders the client lacks or sizes differently (decor scale is not networked) show up here.
fn nearest_entity(feed: &EntityFeed, db: &AssetDb, at: rsf_physics::Vec3) -> String {
    feed.cache
        .iter()
        .filter(|e| e.player.is_none())
        .map(|e| ((v3(e.pos.x, e.pos.y, e.pos.z) - at).length(), e))
        .filter(|(d, _)| *d < 4.0)
        .min_by(|a, b| a.0.total_cmp(&b.0))
        .map_or_else(
            || "none within 4 m".into(),
            |(d, e)| {
                let path = db.catalog.pool_path(e.prefab_id);
                format!("{} {d:.1} m ({})", e.id, path.as_deref().unwrap_or("?"))
            },
        )
}

/// Hands the session the pose for its next tick.
pub fn publish_pose(session: Option<Res<LiveSession>>, lp: Res<LocalPlayer>) {
    let Some(session) = session else { return };
    let Some(body) = lp.body else {
        session.0.set_pose(Pose {
            corrections: lp.corrections_applied,
            ..Pose::default()
        });
        return;
    };
    let i = &lp.intent;
    let sprinting = i.sprinting(&body);
    let mut b = 0;
    for (on, bit) in [
        (i.axes[1] > 0.0, buttons::FORWARD),
        (i.axes[1] < 0.0, buttons::BACKWARD),
        (i.axes[0] < 0.0, buttons::LEFT),
        (i.axes[0] > 0.0, buttons::RIGHT),
        (lp.jump_held, buttons::JUMP),
        (i.crouch, buttons::DUCK),
        (sprinting, buttons::SPRINT),
    ] {
        if on {
            b |= bit;
        }
    }
    session.0.set_pose(Pose {
        active: true,
        feet: [body.feet.x, body.feet.y, body.feet.z],
        yaw: lp.yaw,
        pitch: lp.pitch,
        flags: body.model_flags(sprinting),
        ducking: body.ducking,
        buttons: b,
        corrections: lp.corrections_applied,
    });
}
