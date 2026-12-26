//! A bot's movement: walking around obstacles, teleporting when far.

use rsf_net::Vector3;
use tracing::warn;

use super::{Bot, CLEARANCE, MAX_WALK, PASSABLE};
use crate::bot::observe::Outcome;
use crate::error::Result;
use crate::movement::{TICK_INTERVAL, WALK_SPEED};

impl Bot {
    /// Walks on the terrain at [`WALK_SPEED`] until within `stand` m of `to` (horizontally).
    /// False if a server correction stopped us or it took too long.
    pub async fn walk_to(&mut self, to: &Vector3, stand: f32) -> Result<bool> {
        let per_tick = WALK_SPEED * TICK_INTERVAL.as_secs_f32();
        let from = self.view().pos;
        let far = (from.x - to.x).hypot(from.z - to.z);
        if far <= stand {
            return Ok(true);
        }
        let max_ticks = ((far / per_tick) * 1.5) as u64 + 20;
        let sh = self.sh.clone();
        let target = to.clone();
        let obstacles = self.obstacles(to, stand);
        let c = self.client()?;
        let seen = c.corrections();
        let mut reached = false;
        let (mut left_last, mut ticks, mut blocked) = (far, 0, false);
        let r = c
            .drive(|c, n| {
                ticks = n;
                if c.corrections() != seen || n >= max_ticks {
                    return None;
                }
                let m = c.mover.as_mut()?;
                let (dx, dz) = (target.x - m.pos.x, target.z - m.pos.z);
                let left = dx.hypot(dz);
                left_last = left;
                // Gotcha: the last step lands an ulp short of `stand`; without slack it idled to max_ticks.
                if left <= stand + 0.01 {
                    reached = true;
                    return None;
                }
                let step = per_tick.min(left - stand);
                let want = dx.atan2(dz).to_degrees();
                let (px, pz) = (m.pos.x, m.pos.z);
                let clear = |yaw: f32| {
                    let r = yaw.to_radians();
                    let (x, z) = (px + r.sin() * step, pz + r.cos() * step);
                    obstacles.iter().all(|o| (o.0 - x).hypot(o.1 - z) > CLEARANCE)
                };
                let Some(yaw) = [0.0, 30.0, -30.0, 60.0, -60.0, 90.0, -90.0].into_iter().map(|d| want + d).find(|y| clear(*y)) else {
                    blocked = true;
                    return None;
                };
                m.yaw = yaw;
                m.pitch = 0.0;
                m.step(step);
                if let Some(y) = sh.ground(m.pos.x, m.pos.z) {
                    m.pos.y = y;
                }
                Some((crate::movement::buttons::FORWARD, 0.0))
            })
            .await;
        self.on_result(r)?;
        if !reached {
            let corrected = self.client()?.corrections() != seen;
            warn!(bot = self.idx, ?to, far, left = left_last, ticks, max_ticks, blocked, corrected, "walk stopped short");
        }
        Ok(reached)
    }

    /// The script's `walk <x> <z>`: [`walk_to`](Self::walk_to) all the way (no teleport), noted.
    pub async fn walk_step(&mut self, x: f32, z: f32) -> Result<()> {
        let to = Vector3 { x, y: self.view().pos.y, z };
        let seen = self.client()?.corrections();
        let reached = self.walk_to(&to, 0.5).await?;
        let corrections = (self.client()?.corrections() - seen) as u32;
        let o = Outcome { corrections, error: (!reached).then(|| "stopped short".into()), ..Outcome::default() };
        self.note("move", "walk", serde_json::json!([x, z]), &o);
        Ok(())
    }

    /// Gets within `stand` m of `to`: a walk when it is short, else an admin teleport to the
    /// near side (a 40 m walk is 16 s of a bot doing nothing else).
    pub async fn go_to(&mut self, to: &Vector3, stand: f32) -> Result<bool> {
        let from = self.view().pos;
        let (dx, dz) = (from.x - to.x, from.z - to.z);
        let far = dx.hypot(dz);
        if far - stand <= MAX_WALK {
            return self.walk_to(to, stand).await;
        }
        let k = (stand * 0.8) / far;
        let o = self.teleport(to.x + dx * k, to.y, to.z + dz * k).await?;
        Ok(o.corrections > 0)
    }

    /// World entities a walk steers around (trees, rocks, boxes …), as (x, z); the target and
    /// anything at it are left out.
    fn obstacles(&self, to: &Vector3, stand: f32) -> Vec<(f32, f32)> {
        let v = self.view();
        let t = &self.sh.truth;
        v.near
            .iter()
            .filter(|n| n.parent == 0 && n.player.is_none())
            .filter(|n| !PASSABLE.iter().any(|c| t.is(n.prefab, c)))
            .filter(|n| (n.pos.x - to.x).hypot(n.pos.z - to.z) > stand + CLEARANCE)
            .map(|n| (n.pos.x, n.pos.z))
            .collect()
    }

    /// Admin `teleportpos` to (x, z) on the ground (or `y` without a map); the server's
    /// ForcePosition moves the mover. Its outcome is "corrected" when it worked.
    pub async fn teleport(&mut self, x: f32, y: f32, z: f32) -> Result<Outcome> {
        let y = self.sh.ground(x, z).unwrap_or(y) + 0.05;
        self.teleport_exact(x, y, z).await
    }

    /// Admin `teleportpos` to exactly (x, y, z), e.g. onto a building block.
    pub async fn teleport_exact(&mut self, x: f32, y: f32, z: f32) -> Result<Outcome> {
        let line = format!("global.teleportpos {x},{y},{z}");
        let args = serde_json::json!([x, y, z]);
        let mut tries = 0;
        loop {
            tries += 1;
            let o = self.intent("setup", "global.teleportpos", args.clone(), 0, 1500, |c| c.console(&line)).await?;
            // Gotcha: a tick still in flight makes the anti-hack force the old position right after the teleport.
            let at = self.view().pos;
            if tries == 3 || (at.x - x).hypot(at.z - z) < 0.5 {
                return Ok(o);
            }
            warn!(bot = self.idx, x, z, ?at, "teleport undone");
        }
    }
}
