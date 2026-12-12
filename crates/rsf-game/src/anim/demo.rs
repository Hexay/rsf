//! `--anim-script`: a timed script for the prefab viewer that exercises the animal drivers
//! offline. Times are seconds after the first Animator spawned once loading finished.
//!
//! Commands (`;` or newline separated): `<t> speed <m/s>` (the root walks a 1.5 m radius circle from where it stands, so the
//! locomotion driver sees real motion), `<t> set <param> <float>`, `<t> play <state>` (queued
//! like a `CL_PlayMontageDelayed`), `<t> shot <name>` (`<shot-dir>/<name>.png`), `<t> quit`.

use super::AnimatorPlayer;
use super::montage::{MontageKind, PendingMontages};
use crate::perf::Perf;
use crate::spawn::PrefabInstance;
use bevy::prelude::*;
use bevy::render::view::screenshot::{Screenshot, save_to_disk};
use rsf_assets::anim::crc32;
use std::path::PathBuf;

const CIRCLE_RADIUS: f32 = 1.5;

#[derive(Debug, Clone, PartialEq)]
pub enum Command {
    Speed(f32),
    Set(String, f32),
    Play(String),
    Shot(String),
    Quit,
}

#[derive(Resource, Debug, Clone)]
pub struct Script {
    pub steps: Vec<(f32, Command)>,
    pub shot_dir: PathBuf,
    next: usize,
    start: Option<f32>,
    speed: f32,
    /// Distance walked along the circle.
    walked: f32,
}

pub fn parse(text: &str, shot_dir: PathBuf) -> Result<Script, String> {
    let mut steps = Vec::new();
    for line in text.split([';', '\n']).map(str::trim).filter(|l| !l.is_empty()) {
        let w: Vec<&str> = line.split_whitespace().collect();
        let bad = || format!("--anim-script: bad command {line:?}");
        let t: f32 = w[0].parse().map_err(|_| bad())?;
        let num = |i: usize| w.get(i).and_then(|v| v.parse::<f32>().ok()).ok_or_else(bad);
        let word = |i: usize| w.get(i).map(|s| s.to_string()).ok_or_else(bad);
        let cmd = match w.get(1).copied() {
            Some("speed") => Command::Speed(num(2)?),
            Some("set") => Command::Set(word(2)?, num(3)?),
            Some("play") => Command::Play(word(2)?),
            Some("shot") => Command::Shot(word(2)?),
            Some("quit") => Command::Quit,
            _ => return Err(bad()),
        };
        steps.push((t, cmd));
    }
    steps.sort_by(|a, b| a.0.total_cmp(&b.0));
    Ok(Script { steps, shot_dir, next: 0, start: None, speed: 0.0, walked: 0.0 })
}

#[expect(clippy::too_many_arguments, reason = "Bevy system")]
pub fn run_script(
    mut commands: Commands,
    mut script: ResMut<Script>,
    time: Res<Time<Real>>,
    perf: Res<Perf>,
    mut players: Query<&mut AnimatorPlayer>,
    mut roots: Query<&mut Transform, With<PrefabInstance>>,
    mut montages: ResMut<PendingMontages>,
    mut exit: MessageWriter<AppExit>,
) {
    let now = time.elapsed_secs();
    if script.start.is_none() && perf.loaded.is_some() && !players.is_empty() {
        script.start = Some(now);
    }
    let Some(start) = script.start else { return };
    let s = &mut *script;
    s.walked += s.speed * time.delta_secs();
    for mut root in &mut roots {
        let a = s.walked / CIRCLE_RADIUS;
        root.translation = CIRCLE_RADIUS * Vec3::new(a.cos() - 1.0, 0.0, a.sin());
        // Unity's forward (+Z) is Bevy's -Z.
        root.rotation = Quat::from_rotation_arc(Vec3::NEG_Z, Vec3::new(-a.sin(), 0.0, a.cos()));
    }
    while let Some((t, cmd)) = s.steps.get(s.next).cloned().filter(|(t, _)| now - start >= *t) {
        s.next += 1;
        info!("anim script {t:.2}s: {cmd:?}");
        match cmd {
            Command::Speed(v) => s.speed = v,
            Command::Set(name, v) => players.iter_mut().for_each(|mut p| {
                p.anim.params.set_float(crc32(&name), v);
            }),
            Command::Play(state) => {
                for p in &players {
                    montages.push(p.root, MontageKind::Play(crc32(&state)), now);
                }
            }
            Command::Shot(name) => {
                for p in &players {
                    let walk = p.anim.params.float(super::locomotion::WALK_SPEED);
                    let state = p.anim.current(0).map(|c| (p.anim.graph.state(0, c.state).name_id, c.time));
                    info!("shot {name}: state {state:x?} walkSpeed {walk:.2} fading {}", p.anim.in_transition(0));
                }
                let path = s.shot_dir.join(format!("{name}.png"));
                commands.spawn(Screenshot::primary_window()).observe(save_to_disk(path));
            }
            Command::Quit => {
                exit.write(AppExit::Success);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_and_orders_commands() -> Result<(), String> {
        let s = parse("2 shot a; 0 speed 1.5\n1 play wolf_howl;1 set prowlWeight 1;3 quit", "o".into())?;
        let cmds: Vec<_> = s.steps.iter().map(|(t, c)| (*t, c.clone())).collect();
        assert_eq!(cmds[0], (0.0, Command::Speed(1.5)));
        assert_eq!(cmds[3], (2.0, Command::Shot("a".into())));
        assert_eq!(cmds.len(), 5);
        assert!(parse("x speed 1", "o".into()).is_err());
        assert!(parse("1 dance", "o".into()).is_err());
        Ok(())
    }
}
