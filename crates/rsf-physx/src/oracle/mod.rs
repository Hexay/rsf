//! Parser for DropOracle's answers (tools/truth/src/DropOracle.cs): global settings, then per case
//! the ground, the body, its colliders and one state per Physics.Simulate step; a pile's other
//! bodies as `xbody`/`xcol`/`xs` (DropPile.cs).

mod types;

pub use types::*;

fn owner(word: &str) -> Result<Option<Owner>, String> {
    if word == "-" {
        return Ok(None);
    }
    let parts: Vec<&str> = word.split(',').collect();
    let [prefab, f @ ..] = parts.as_slice() else { return Err("empty owner".into()) };
    let f: Vec<f32> = f.iter().map(|s| hex(s)).collect::<Result<_, _>>()?;
    if f.len() != 10 {
        return Err(format!("owner {word}: want 10 floats"));
    }
    Ok(Some(Owner { prefab: prefab.replace('|', " "), p: [f[0], f[1], f[2]], q: [f[3], f[4], f[5], f[6]], scale: [f[7], f[8], f[9]] }))
}

struct Words<'a>(std::iter::Peekable<std::str::SplitWhitespace<'a>>);

impl Words<'_> {
    fn word(&mut self) -> Result<&str, String> {
        self.0.next().ok_or_else(|| "short line".to_string())
    }
    fn f(&mut self) -> Result<f32, String> {
        let s = self.word()?;
        u32::from_str_radix(s, 16).map(f32::from_bits).map_err(|e| format!("{s}: {e}"))
    }
    fn n<const N: usize>(&mut self) -> Result<[f32; N], String> {
        let mut out = [0.0; N];
        for v in &mut out {
            *v = self.f()?;
        }
        Ok(out)
    }
    fn u(&mut self) -> Result<u32, String> {
        let s = self.word()?;
        s.parse().map_err(|e| format!("{s}: {e}"))
    }
    fn material(&mut self) -> Result<Option<[f32; 5]>, String> {
        if self.word()? == "def" {
            return Ok(None);
        }
        let [sf, df, rest] = self.n::<3>()?;
        Ok(Some([sf, df, rest, self.u()? as f32, self.u()? as f32]))
    }
}

pub fn parse(text: &str) -> Result<Answers, String> {
    let mut a = Answers::default();
    for (no, line) in text.lines().enumerate() {
        parse_line(&mut a, line).map_err(|e| format!("line {}: {e}", no + 1))?;
    }
    Ok(a)
}

fn parse_line(a: &mut Answers, line: &str) -> Result<(), String> {
    let mut w = Words(line.split_whitespace().peekable());
    let Ok(tag) = w.word().map(str::to_owned) else { return Ok(()) };
    let tag = tag.as_str();
    if tag == "setting" {
        let mut key = w.word()?.to_string();
        if key == "collides" {
            key = format!("collides {}", w.word()?);
        }
        let rest: Vec<&str> = w.0.collect();
        a.settings.insert(key, rest.join(" "));
        return Ok(());
    }
    if tag == "case" {
        a.cases.push(Case {
            name: w.word()?.into(),
            body_spec: w.word()?.into(),
            ground_spec: w.word()?.into(),
            prefab: w.word()?.into(),
            ..Case::default()
        });
        return Ok(());
    }
    if tag.starts_with("census") || tag == "trackers" {
        return Ok(());
    }
    let case = a.cases.last_mut().ok_or("data before the first case")?;
    match tag {
        "pool-pre" | "px" | "act" | "bpscan" | "bpmgr" | "bpobj" | "prop" => {}
        "core" => {
            if w.word()? == "step" {
                let (k, i) = (w.u()? as usize, w.u()? as usize);
                if w.word().map_or(true, |x| x == "?") {
                    let gone = if i == 0 { Some(&mut case.gone) } else { case.extras.get_mut(i - 1).map(|x| &mut x.gone) };
                    if let Some(g) = gone {
                        g.get_or_insert(k);
                    }
                }
            }
        }
        "ids" => {
            let i = w.u()? as usize;
            if w.word()? == "rid" {
                if let Ok(r) = w.word()?.parse::<u32>() {
                    case.rigid_ids.push((i, r));
                }
            }
        }
        "ground" => {
            case.ground = Ground {
                p: w.n()?,
                q: w.n()?,
                half: w.n()?,
                material: w.material()?,
                contact_offset: w.f()?,
            }
        }
        "body" => case.body = body(&mut w)?,
        "col" => case.colliders.push(collider(&mut w)?),
        "scol" => case.surface_collider = Some(collider(&mut w)?),
        "surface" => {
            case.surface = Some(Surface { kind: w.word()?.into(), name: w.word()?.into(), layer: w.u()?, point: w.n()?, normal: w.n()? })
        }
        "terrain" => {
            case.terrain = Some(TerrainDump {
                position: w.n()?,
                size: w.n()?,
                res: w.u()?,
                contact_offset: w.f()?,
                material: w.material()?,
                ..TerrainDump::default()
            })
        }
        "patch" => {
            let t = case.terrain.as_mut().ok_or("patch before terrain")?;
            [t.x0, t.z0, t.w, t.h] = [w.u()?, w.u()?, w.u()?, w.u()?];
            t.heights = (0..t.w * t.h).map(|_| w.f()).collect::<Result<_, _>>()?;
            t.solid = (0..(t.w - 1) * (t.h - 1)).map(|_| w.u().map(|v| v == 1)).collect::<Result<_, _>>()?;
        }
        "near" => case.near.push((w.word()?.into(), w.word()?.into(), w.u()?, w.n()?)),
        "ncol" => {
            let o = owner(w.word()?)?;
            case.ncol.push((o, collider(&mut w)?));
        }
        "nrb" => case.ncol_rb.push((w.u()? == 1, w.u()? == 1)),
        "ct" => {
            let t: Vec<&str> = line.split_whitespace().take(4).collect();
            if t.len() == 4 && (!t[2].starts_with('-') || !t[3].starts_with('-')) {
                case.contacts.push(line.to_string());
            }
        }
        "s" => {
            w.u()?;
            case.states.push(w.n()?);
            case.sleeping.push(w.u()? == 1);
        }
        "xbody" => {
            w.u()?;
            let (spec, at) = (w.word()?.to_string(), w.u()? as usize);
            case.extras.push(Extra { spec, at, body: body(&mut w)?, ..Extra::default() });
        }
        "xcol" | "xs" => {
            let i = w.u()? as usize;
            let x = case.extras.get_mut(i.wrapping_sub(1)).ok_or_else(|| format!("{tag} before xbody {i}"))?;
            if tag == "xcol" {
                x.colliders.push(collider(&mut w)?);
            } else {
                w.u()?;
                x.states.push(w.n()?);
                x.sleeping.push(w.u()? == 1);
            }
        }
        _ => return Err(format!("unknown tag {tag}")),
    }
    Ok(())
}

fn body(w: &mut Words) -> Result<BodyDump, String> {
    let mut b = BodyDump { mass: w.f()?, inertia: w.n()?, inertia_rot: w.n()?, com: w.n()?, ..BodyDump::default() };
    [b.linear_damping, b.angular_damping, b.sleep_threshold, b.max_angular_velocity] = w.n()?;
    b.max_depenetration_velocity = w.f()?;
    b.pos_iters = w.u()?;
    b.vel_iters = w.u()?;
    b.ccd = w.word()?.into();
    w.word()?;
    b.kinematic = w.u()? == 1;
    w.u()?;
    b.layer = w.u()?;
    if w.word().is_ok() {
        b.world_com = w.n().ok();
    }
    Ok(b)
}

fn collider(w: &mut Words) -> Result<Collider, String> {
    let kind = w.word()?.into();
    let trigger = w.u()? == 1;
    let enabled = w.u()? == 1;
    Ok(Collider {
        kind,
        trigger,
        enabled,
        layer: w.u()?,
        rel_p: w.n()?,
        rel_q: w.n()?,
        lossy: w.n()?,
        contact_offset: w.f()?,
        material: w.material()?,
        bounds: w.n()?,
        params: w.0.by_ref().map(str::to_string).collect(),
    })
}

/// One SceneDump line (`scene <owner> <path> <Col fields>`): owner, hierarchy path, collider.
pub fn scene_line(line: &str) -> Result<Option<(Option<Owner>, String, Collider)>, String> {
    let Some(rest) = line.strip_prefix("scene ") else { return Ok(None) };
    let mut w = Words(rest.split_whitespace().peekable());
    let o = owner(w.word()?)?;
    let path = w.word()?.to_string();
    Ok(Some((o, path, collider(&mut w)?)))
}

/// A hex-f32 word from a collider's `params`.
pub fn hex(s: &str) -> Result<f32, String> {
    u32::from_str_radix(s, 16).map(f32::from_bits).map_err(|e| format!("{s}: {e}"))
}
