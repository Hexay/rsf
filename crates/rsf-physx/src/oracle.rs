//! Parser for DropOracle's answers (tools/truth/src/DropOracle.cs): global settings, then per case
//! the ground, the body, its colliders and one state per Physics.Simulate step.

use std::collections::BTreeMap;

#[derive(Debug, Default)]
pub struct Answers {
    pub settings: BTreeMap<String, String>,
    pub cases: Vec<Case>,
}

#[derive(Debug, Default)]
pub struct Case {
    pub name: String,
    pub body_spec: String,
    pub ground_spec: String,
    pub prefab: String,
    pub ground: Ground,
    pub body: BodyDump,
    pub colliders: Vec<Collider>,
    pub states: Vec<[f32; 13]>,
    pub sleeping: Vec<bool>,
}

#[derive(Debug, Default)]
pub struct Ground {
    pub p: [f32; 3],
    pub q: [f32; 4],
    pub half: [f32; 3],
    pub material: Option<[f32; 5]>,
    pub contact_offset: f32,
}

#[derive(Debug, Default)]
pub struct BodyDump {
    pub mass: f32,
    pub inertia: [f32; 3],
    pub inertia_rot: [f32; 4],
    pub com: [f32; 3],
    pub linear_damping: f32,
    pub angular_damping: f32,
    pub sleep_threshold: f32,
    pub max_angular_velocity: f32,
    pub max_depenetration_velocity: f32,
    pub pos_iters: u32,
    pub vel_iters: u32,
    pub ccd: String,
    pub kinematic: bool,
    pub layer: u32,
}

#[derive(Debug, Default)]
pub struct Collider {
    pub kind: String,
    pub trigger: bool,
    pub enabled: bool,
    pub layer: u32,
    pub rel_p: [f32; 3],
    pub rel_q: [f32; 4],
    pub lossy: [f32; 3],
    pub contact_offset: f32,
    pub material: Option<[f32; 5]>,
    pub bounds: [f32; 6],
    /// Box: center3 size3. Sphere: center3 r. Capsule: center3 r h dir. Mesh: raw words.
    pub params: Vec<String>,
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
    let Ok(tag) = w.word() else { return Ok(()) };
    if tag == "setting" {
        let key = w.word()?.to_string();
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
    let case = a.cases.last_mut().ok_or("data before the first case")?;
    match tag {
        "ground" => {
            case.ground = Ground {
                p: w.n()?,
                q: w.n()?,
                half: w.n()?,
                material: w.material()?,
                contact_offset: w.f()?,
            }
        }
        "body" => {
            let b = &mut case.body;
            b.mass = w.f()?;
            b.inertia = w.n()?;
            b.inertia_rot = w.n()?;
            b.com = w.n()?;
            [b.linear_damping, b.angular_damping, b.sleep_threshold, b.max_angular_velocity] = w.n()?;
            b.max_depenetration_velocity = w.f()?;
            b.pos_iters = w.u()?;
            b.vel_iters = w.u()?;
            b.ccd = w.word()?.into();
            w.word()?;
            b.kinematic = w.u()? == 1;
            w.u()?;
            b.layer = w.u()?;
        }
        "col" => {
            let kind = w.word()?.into();
            let trigger = w.u()? == 1;
            let enabled = w.u()? == 1;
            case.colliders.push(Collider {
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
                params: w.0.map(str::to_string).collect(),
            });
        }
        "s" => {
            w.u()?;
            case.states.push(w.n()?);
            case.sleeping.push(w.u()? == 1);
        }
        _ => return Err(format!("unknown tag {tag}")),
    }
    Ok(())
}

/// A hex-f32 word from a collider's `params`.
pub fn hex(s: &str) -> Result<f32, String> {
    u32::from_str_radix(s, 16).map(f32::from_bits).map_err(|e| format!("{s}: {e}"))
}
