//! Minimal HUD for a live join: position, ground state, ticks, corrections, the server's echo
//! rate and the tracking error. Ping: rsf-raknet's driver handle doesn't expose its RTT yet.

use crate::net::LiveSession;
use crate::net::entities::EntityFeed;
use crate::player::track::Tracker;
use crate::player::{CameraMode, LocalPlayer};
use bevy::prelude::*;
use bevy::ui::px;

#[derive(Component)]
pub struct HudText;

/// Echo-rate window.
const RATE_WINDOW: f32 = 1.0;

#[derive(Default)]
pub struct EchoRate {
    since: f32,
    count_at: u64,
    rate: f32,
}

pub fn spawn_hud(mut commands: Commands) {
    commands.spawn((
        HudText,
        Text::new("joining..."),
        TextFont::from_font_size(15.0),
        TextColor(Color::WHITE),
        BackgroundColor(Color::srgba(0.0, 0.0, 0.0, 0.45)),
        Node {
            position_type: PositionType::Absolute,
            top: px(6),
            left: px(6),
            padding: UiRect::all(px(6)),
            ..default()
        },
    ));
}

#[allow(clippy::too_many_arguments)]
pub fn update_hud(
    time: Res<Time<Real>>,
    lp: Res<LocalPlayer>,
    mode: Res<CameraMode>,
    feed: Res<EntityFeed>,
    tracker: Res<Tracker>,
    session: Option<Res<LiveSession>>,
    mut echo: Local<EchoRate>,
    mut text: Query<&mut Text, With<HudText>>,
) {
    let Ok(mut text) = text.single_mut() else {
        return;
    };
    let t = time.elapsed_secs();
    if t - echo.since >= RATE_WINDOW {
        echo.rate = (feed.own_updates - echo.count_at) as f32 / (t - echo.since);
        echo.since = t;
        echo.count_at = feed.own_updates;
    }
    let status = session.map(|s| s.0.status()).unwrap_or_default();
    let body = match lp.body {
        Some(b) => format!(
            "pos {:.2} {:.2} {:.2}  {}{}  speed {:.1} m/s",
            b.feet.x,
            b.feet.y,
            b.feet.z,
            if b.grounded { "grounded" } else { "airborne" },
            if b.ducking > 0.5 { " crouched" } else { "" },
            b.velocity.x.hypot(b.velocity.z)
        ),
        None if status.sleeping => "asleep (pressing jump to wake)".into(),
        None => "waiting for our player".into(),
    };
    let server = feed.own_entity().map_or("-".into(), |o| {
        format!("{:.2} {:.2} {:.2}", o.pos.x, o.pos.y, o.pos.z)
    });
    let state = match &status.ended {
        Some(e) => format!("session ended: {e}"),
        None if status.joined => "in game".into(),
        None => "joining".into(),
    };
    **text = format!(
        "{body}\nyaw {:.1} pitch {:.1}  view {:?}\nserver {server}  echo {:.1}/s  err {:.2} m \
         (lag-comp {:.2})\nticks sent {}  corrections {}  ping n/a  {state}\n\
         F1 fly cam  F2 server gizmo  click grab  Esc release",
        lp.yaw,
        lp.pitch,
        *mode,
        echo.rate,
        tracker.last.now,
        tracker.last.lagged,
        status.ticks,
        status.corrections,
    );
}
