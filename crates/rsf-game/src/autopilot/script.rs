//! The `--autopilot <file>` script: one command per line, `#` starts a comment.
//!
//! ```text
//! wait <s>                        stand still
//! yaw <deg> | turn <deg> | pitch <deg>   view angles (Unity degrees; pitch + looks down)
//! move <s> <keys>                 keys: w a s d sprint crouch, e.g. `move 3 w sprint`
//! jump                            jump and wait for the landing
//! hop                             press jump and go on at once
//! faceplayer                      turn toward the nearest other player
//! goto <x>,<z> <timeout-s> [sprint]   walk toward a point (reports blocked / reached)
//! shot <name>                     screenshot to <shot-dir>/<name>.png
//! console <command...>            client console command (e.g. global.teleportpos x,y,z)
//! fly | walk                      F1 camera modes
//! cam <x,y,z> <x,y,z>             fly camera eye and look-at point (Unity space)
//! quit                            print the summary and exit
//! ```

#[derive(Clone, Debug, PartialEq)]
pub enum Step {
    Wait(f32),
    Yaw(f32),
    Turn(f32),
    Pitch(f32),
    Move {
        seconds: f32,
        axes: [f32; 2],
        sprint: bool,
        crouch: bool,
    },
    Jump,
    /// Press jump and go on at once (for a mid-air screenshot).
    Hop,
    /// Turn toward the nearest other player.
    FacePlayer,
    Goto {
        x: f32,
        z: f32,
        timeout: f32,
        sprint: bool,
    },
    Shot(String),
    Console(String),
    Fly(bool),
    Cam {
        eye: [f32; 3],
        look: [f32; 3],
    },
    Quit,
}

fn num(s: Option<&str>, line: usize) -> Result<f32, String> {
    let s = s.ok_or_else(|| format!("line {line}: missing number"))?;
    s.parse()
        .map_err(|_| format!("line {line}: not a number: {s}"))
}

fn point<const N: usize>(s: Option<&str>, line: usize) -> Result<[f32; N], String> {
    let s = s.ok_or_else(|| format!("line {line}: missing point"))?;
    let v: Vec<f32> = s
        .split(',')
        .map(|p| num(Some(p.trim()), line))
        .collect::<Result<_, _>>()?;
    v.try_into()
        .map_err(|_| format!("line {line}: want {N} comma-separated numbers, got {s}"))
}

fn movement(seconds: f32, keys: &[&str], line: usize) -> Result<Step, String> {
    let (mut axes, mut sprint, mut crouch) = ([0.0f32; 2], false, false);
    for k in keys {
        match *k {
            "w" => axes[1] += 1.0,
            "s" => axes[1] -= 1.0,
            "a" => axes[0] -= 1.0,
            "d" => axes[0] += 1.0,
            "sprint" => sprint = true,
            "crouch" => crouch = true,
            other => return Err(format!("line {line}: unknown key {other}")),
        }
    }
    Ok(Step::Move {
        seconds,
        axes,
        sprint,
        crouch,
    })
}

pub fn parse_script(text: &str) -> Result<Vec<Step>, String> {
    let mut steps = Vec::new();
    for (i, raw) in text.lines().enumerate() {
        let line = i + 1;
        let body = raw.split('#').next().unwrap_or("").trim();
        let mut w = body.split_whitespace();
        let Some(cmd) = w.next() else { continue };
        let step = match cmd {
            "wait" => Step::Wait(num(w.next(), line)?),
            "yaw" => Step::Yaw(num(w.next(), line)?),
            "turn" => Step::Turn(num(w.next(), line)?),
            "pitch" => Step::Pitch(num(w.next(), line)?),
            "move" => {
                let seconds = num(w.next(), line)?;
                movement(seconds, &w.collect::<Vec<_>>(), line)?
            }
            "jump" => Step::Jump,
            "hop" => Step::Hop,
            "faceplayer" => Step::FacePlayer,
            "goto" => {
                let [x, z] = point::<2>(w.next(), line)?;
                let timeout = num(w.next(), line)?;
                Step::Goto {
                    x,
                    z,
                    timeout,
                    sprint: w.next() == Some("sprint"),
                }
            }
            "shot" => Step::Shot(
                w.next()
                    .ok_or_else(|| format!("line {line}: shot needs a name"))?
                    .to_string(),
            ),
            "console" => Step::Console(w.collect::<Vec<_>>().join(" ")),
            "fly" => Step::Fly(true),
            "walk" => Step::Fly(false),
            "cam" => Step::Cam {
                eye: point::<3>(w.next(), line)?,
                look: point::<3>(w.next(), line)?,
            },
            "quit" => Step::Quit,
            other => return Err(format!("line {line}: unknown command {other}")),
        };
        steps.push(step);
    }
    Ok(steps)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_every_command() -> Result<(), String> {
        let s = parse_script(
            "# square\nwait 2\nyaw 90 # east\nturn -45\npitch 10\nmove 3 w sprint\n\
             move 1.5 s a crouch\njump\ngoto -10.5,20 15 sprint\nshot terrain\n\
             console global.teleportpos 1,2,3\nfly\ncam 1,2,3 4,5,6\nwalk\nquit\n",
        )?;
        assert_eq!(s.len(), 14);
        assert_eq!(s[1], Step::Yaw(90.0));
        assert_eq!(
            s[4],
            Step::Move {
                seconds: 3.0,
                axes: [0.0, 1.0],
                sprint: true,
                crouch: false
            }
        );
        assert_eq!(
            s[5],
            Step::Move {
                seconds: 1.5,
                axes: [-1.0, -1.0],
                sprint: false,
                crouch: true
            }
        );
        assert_eq!(
            s[7],
            Step::Goto {
                x: -10.5,
                z: 20.0,
                timeout: 15.0,
                sprint: true
            }
        );
        assert_eq!(s[9], Step::Console("global.teleportpos 1,2,3".into()));
        assert_eq!(s[13], Step::Quit);
        Ok(())
    }

    #[test]
    fn reports_bad_lines() {
        assert!(parse_script("skip").is_err());
        assert!(parse_script("move x w").is_err());
        assert!(parse_script("move 1 q").is_err());
        assert!(parse_script("goto 1 5").is_err());
        assert!(parse_script("cam 1,2 3,4,5").is_err());
    }
}
