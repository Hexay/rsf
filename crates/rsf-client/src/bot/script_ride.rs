//! `ride <prefab> <x> <y> <z> <ms> [m/s] [yaw metres]` (with the last two: then jumps off that way): admin teleport to a point of the nearest one's own space (a ship's
//! deck), then tick for `ms` under whatever parents us, as the real client does ([`Client::follow_parent`]):
//! standing, or walking to and fro at `m/s`, 2 s each way.

use rsf_net::Vector3;

use super::agent::Bot;
use super::script_ent::{missing, nearest};
use super::view::Near;
use crate::client::Client;
use crate::error::Result;
use crate::movement::{TICK_INTERVAL, WALK_SPEED, buttons};

const LEG_MS: u64 = 2000;
/// The step off: a player's jump (metres, up in so many ms), then down until the server stops us.
const JUMP: f32 = 1.0;
const JUMP_MS: u64 = 400;
const FALL_SPEED: f32 = 3.0;

/// [`nearest`], else the nearest unparented one the server sent us, however far.
pub(super) fn nearest_sent(bot: &mut Bot, short: &str) -> Option<Near> {
    if let Some(n) = nearest(bot, short) {
        return Some(n);
    }
    let from = bot.view().pos;
    let sent: Vec<_> = bot.client().ok()?.cache.iter().map(|e| (e.id, e.prefab_id, e.pos.clone(), e.flags, e.parent)).collect();
    let t = &bot.sh.truth;
    let named = sent.into_iter().filter(|e| e.4 == 0 && t.short(e.1).eq_ignore_ascii_case(short));
    named
        .map(|(id, prefab, pos, flags, parent)| {
            let dist = ((pos.x - from.x).powi(2) + (pos.y - from.y).powi(2) + (pos.z - from.z).powi(2)).sqrt();
            Near { id, prefab, pos, flags, dist, parent, player: None }
        })
        .min_by(|a, b| a.dist.total_cmp(&b.dist))
}

pub async fn ride(bot: &mut Bot, short: &str, at: [f32; 3], ms: u64, speed: f32, off: Option<(f32, f32)>) -> Result<()> {
    let Some(n) = nearest_sent(bot, short) else { return missing(bot, "ride", short) };
    let Some(yaw) = bot.client()?.cache.get(n.id).map(|e| e.rot.y) else { return missing(bot, "ride", "rotation") };
    let (s, k) = yaw.to_radians().sin_cos();
    let (x, z) = (at[0] * k + at[2] * s, at[2] * k - at[0] * s);
    bot.teleport_exact(n.pos.x + x, n.pos.y + at[1], n.pos.z + z).await?;

    let tick = TICK_INTERVAL.as_millis() as u64;
    let step = speed * TICK_INTERVAL.as_secs_f32();
    let mut now = 0;
    let c: &mut Client = bot.client()?;
    c.drive_with(|c| {
        c.follow_parent();
        now += tick;
        if now > ms {
            let (corrections, m) = (c.corrections(), c.mover_mut()?);
            let (yaw, metres) = off?;
            let left = now - ms;
            tracing::info!(left, m.parent, pos = ?m.pos, corrections, "script: ride off");
            m.yaw = yaw;
            let over = JUMP_MS + (metres / WALK_SPEED * 1000.0) as u64;
            return match left {
                _ if left <= JUMP_MS => {
                    m.pos.y += JUMP * tick as f32 / JUMP_MS as f32;
                    Some(buttons::JUMP)
                }
                _ if left <= over => {
                    m.step(WALK_SPEED * TICK_INTERVAL.as_secs_f32());
                    Some(buttons::FORWARD)
                }
                _ if left <= over + LEG_MS => {
                    m.pos.y -= FALL_SPEED * TICK_INTERVAL.as_secs_f32();
                    Some(0)
                }
                _ => None,
            };
        }
        if now / LEG_MS != (now - tick) / LEG_MS {
            let (corrections, m) = (c.corrections(), c.mover_mut()?);
            tracing::info!(now, m.parent, pos = ?m.pos, corrections, "script: ride");
        }
        if step == 0.0 {
            return Some(0);
        }
        let back = (now / LEG_MS) % 2 == 1;
        c.mover_mut()?.step(if back { -step } else { step });
        Some(if back { buttons::BACKWARD } else { buttons::FORWARD })
    })
    .await?;
    if let Some(m) = c.mover_mut() {
        m.parent = 0;
    }
    let pos = c.cache.own_player().map_or(Vector3::default(), |e| e.pos.clone());
    tracing::info!(?pos, "script: ride done");
    Ok(())
}
