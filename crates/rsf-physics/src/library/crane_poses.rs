//! Magnet crane fixed-step poses (`.crn` sidecar, RSFCRN01) from truth `craneposes.json` (tools/truth
//! `CranePoseDump.cs`): a fresh crane's colliders per Fixed-mode Animator step since spawn in the
//! default synced state (`trajectory`; step 0 = spawn), paired by the bake's part key as `door_poses`.
//! Past the recorded steps a pose repeats with `period`, which the bake takes from the trajectory
//! and checks against the dump's 600-step default-state run (`convergence.default`, per collider
//! `states.default` change count and last change). Old readers ignore the file.

use std::collections::HashMap;
use std::io;

use serde_json::Value;

use super::codec::{Reader, bad, put_chain, put_str, put_u32, read_chain};
use super::door_poses::{Key, collider, same_chain, trs};
use super::{ColliderLibrary, Part, Trs};

const MAGIC: &[u8; 8] = b"RSFCRN01";

/// A part's chain changes since spawn: (first step, chain), from step 0.
type Changes = Vec<(u32, Vec<Trs>)>;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct CranePoses {
    /// The last step the trajectory recorded.
    pub steps: u32,
    /// The period every collider repeats with from step 1 on; 0 when the dump doesn't prove one.
    pub period: u32,
    /// Per part whose chain somewhere differs from the baked one.
    pub parts: Vec<(u32, Changes)>,
}

impl CranePoses {
    /// The recorded step with the pose of `step` steps since spawn.
    fn recorded(&self, step: u32) -> u32 {
        match step {
            s if s <= self.steps => s,
            // TODO(exact): no proven period past the recording: the step-1 pose (the clip isn't ported)
            _ if self.period == 0 => 1,
            s => s - (s - self.steps).div_ceil(self.period) * self.period,
        }
    }

    /// Part `i`'s chain `step` fixed steps after spawn, if it isn't the baked one.
    pub fn pose(&self, i: u32, step: u32) -> Option<&[Trs]> {
        let (_, changes) = self.parts.iter().find(|p| p.0 == i)?;
        at(changes, self.recorded(step))
    }

    /// Whether a part's chain at `step` differs from the step before's.
    pub fn moves_at(&self, step: u32) -> bool {
        let (now, before) = (self.recorded(step), self.recorded(step.saturating_sub(1)));
        step > 0 && self.parts.iter().any(|(_, c)| at(c, now).map(<[Trs]>::as_ptr) != at(c, before).map(<[Trs]>::as_ptr))
    }
}

fn at(changes: &Changes, step: u32) -> Option<&[Trs]> {
    changes.iter().rev().find(|c| c.0 <= step).map(|c| c.1.as_slice())
}

impl ColliderLibrary {
    /// Prefab `id`'s magnet-crane poses.
    pub fn crane_poses(&self, id: u32) -> Option<&CranePoses> {
        self.cranes.get(&id)
    }

    /// Gives prefab `id` crane poses (fixtures; bakes read them from truth).
    pub fn set_crane_poses(&mut self, id: u32, poses: CranePoses) {
        self.cranes.insert(id, poses);
    }

    pub fn cranes_path(colliders: &std::path::Path) -> std::path::PathBuf {
        colliders.with_extension("crn")
    }
}

/// Per dumped prefab: (id, colliders paired, unpaired).
pub(super) type Pairs = Vec<(u32, usize, usize)>;

pub(super) fn attach(prefabs: &HashMap<u32, Vec<Part>>, keys: &HashMap<u32, Vec<Key>>, text: &str) -> io::Result<(HashMap<u32, CranePoses>, Pairs)> {
    let bad = |m: &str| io::Error::new(io::ErrorKind::InvalidData, format!("craneposes.json: {m}"));
    let v: Value = serde_json::from_str(text).map_err(|e| bad(&e.to_string()))?;
    let (mut out, mut pairs) = (HashMap::new(), Vec::new());
    for rec in v["prefabs"].as_array().ok_or_else(|| bad("no prefabs"))? {
        let id = rec["prefabID"].as_u64().ok_or_else(|| bad("no prefabID"))? as u32;
        let (Some(parts), Some(keys)) = (prefabs.get(&id), keys.get(&id)) else { continue };
        let tr = &rec["trajectory"];
        let steps = tr["steps"].as_u64().ok_or_else(|| bad(&format!("prefab {id}: no trajectory steps")))? as u32;
        let dumped = rec["colliders"].as_array().ok_or_else(|| bad(&format!("prefab {id}: no colliders")))?;
        let moves = tr["colliders"].as_array().filter(|t| t.len() == dumped.len()).ok_or_else(|| bad(&format!("prefab {id}: trajectory colliders ≠ colliders")))?;
        let all: Vec<Changes> = moves.iter().map(|t| changes(t).ok_or_else(|| bad(&format!("prefab {id}: a malformed trajectory")))).collect::<io::Result<_>>()?;
        let (mut cp, mut paired) = (CranePoses { steps, period: period(&all, steps, rec), parts: Vec::new() }, 0);
        for (c, ch) in dumped.iter().zip(all) {
            let Some(i) = collider(c).and_then(|d| parts.iter().zip(keys).position(|(p, k)| d.is(k, p))) else { continue };
            paired += 1;
            if ch.iter().any(|(_, chain)| !same_chain(chain, &parts[i].chain)) {
                cp.parts.push((i as u32, ch));
            }
        }
        cp.parts.sort_unstable_by_key(|p| p.0);
        pairs.push((id, paired, parts.len() - paired));
        if !cp.parts.is_empty() {
            out.insert(id, cp);
        }
    }
    pairs.sort_unstable();
    Ok((out, pairs))
}

/// A trajectory collider's `changes`: `[[step, chain], …]`, first at step 0.
fn changes(t: &Value) -> Option<Changes> {
    let ch: Changes = t["changes"].as_array()?.iter().map(|c| Some((c.get(0)?.as_u64()? as u32, c.get(1)?.as_array()?.iter().map(trs).collect::<Option<_>>()?))).collect::<Option<_>>()?;
    (ch.first()?.0 == 0).then_some(ch)
}

/// The smallest period every collider's recorded steps 1..=`steps` repeat with, if repeating it
/// gives each collider the change count and last change of the dump's default-state run; else 0.
fn period(all: &[Changes], steps: u32, rec: &Value) -> u32 {
    let bits = |c: &[Trs]| c.iter().flat_map(|t| [t.position.x, t.position.y, t.position.z, t.rotation.x, t.rotation.y, t.rotation.z, t.rotation.w, t.scale.x, t.scale.y, t.scale.z].map(f32::to_bits)).collect::<Vec<_>>();
    let seqs: Vec<Vec<Vec<u32>>> = all.iter().map(|c| (0..=steps).map(|s| bits(at(c, s).unwrap_or_default())).collect()).collect();
    let Some(p) = (1..=steps / 2).find(|&p| seqs.iter().all(|q| (1 + p..=steps).all(|s| q[s as usize] == q[(s - p) as usize]))) else { return 0 };
    let Some(run) = rec["convergence"]["default"]["steps"].as_u64() else { return 0 };
    let checked = rec["colliders"].as_array().into_iter().flatten().zip(&seqs).all(|(c, q)| {
        let pose = |s: u64| if s <= u64::from(steps) { &q[s as usize] } else { &q[(s - (s - u64::from(steps)).div_ceil(u64::from(p)) * u64::from(p)) as usize] };
        let moved: Vec<u64> = (1..=run).filter(|&s| pose(s) != pose(s - 1)).collect();
        let d = &c["states"]["default"];
        d["changes"].as_u64() == Some(moved.len() as u64) && d["lastChange"].as_u64() == Some(moved.last().copied().unwrap_or(0))
    });
    if checked { p } else { 0 }
}

pub(super) fn encode(build: &str, cranes: &HashMap<u32, CranePoses>) -> Vec<u8> {
    let mut w = MAGIC.to_vec();
    put_str(&mut w, build);
    let mut ids: Vec<u32> = cranes.keys().copied().collect();
    ids.sort_unstable();
    put_u32(&mut w, ids.len() as u32);
    for id in ids {
        let c = &cranes[&id];
        for x in [id, c.steps, c.period, c.parts.len() as u32] {
            put_u32(&mut w, x);
        }
        for (i, changes) in &c.parts {
            put_u32(&mut w, *i);
            put_u32(&mut w, changes.len() as u32);
            for (step, chain) in changes {
                put_u32(&mut w, *step);
                put_chain(&mut w, chain);
            }
        }
    }
    w
}

pub(super) fn decode(bytes: &[u8]) -> io::Result<(String, HashMap<u32, CranePoses>)> {
    let mut r = Reader { bytes, at: 0 };
    if r.take(8)? != MAGIC {
        return Err(bad("not a crane sidecar (bad magic)"));
    }
    let build = r.string()?;
    let mut out = HashMap::new();
    for _ in 0..r.u32()? {
        let (id, steps, period) = (r.u32()?, r.u32()?, r.u32()?);
        let part = |r: &mut Reader| -> io::Result<(u32, Changes)> {
            let i = r.u32()?;
            let changes = (0..r.u32()?).map(|_| Ok((r.u32()?, read_chain(r)?))).collect::<io::Result<_>>()?;
            Ok((i, changes))
        };
        let parts = (0..r.u32()?).map(|_| part(&mut r)).collect::<io::Result<_>>()?;
        out.insert(id, CranePoses { steps, period, parts });
    }
    if r.at != r.bytes.len() {
        return Err(bad("trailing bytes after the crane poses"));
    }
    Ok((build, out))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::library::PartShape;
    use crate::math::{Quat, v3};

    const P: &str = r#"{"p":[0,0.5,0],"r":[0,0,0,1],"s":[1,1,1]}"#;
    const A: &str = r#"{"p":[0,0.75,0],"r":[0,0,0,1],"s":[1,1,1]}"#;
    const B: &str = r#"{"p":[0,0.875,0],"r":[0,0,0,1],"s":[1,1,1]}"#;

    /// Part 0 alternates A/B from step 1 (period 2), part 1 moves once; a 10-step default run.
    fn dump(arm_changes: u32) -> String {
        let collider = |name: &str, n: u32, last: u32| {
            format!(r#"{{"type":"BoxCollider","names":[["{name}",0,1]],"ordinal":0,"layer":0,"center":[0,0,0],"size":[1,1,1],"states":{{"default":{{"changes":{n},"lastChange":{last}}}}}}}"#)
        };
        let (arm, base) = (collider("arm", arm_changes, 10), collider("base", 1, 1));
        let alt = format!("[[0,[{P}]],[1,[{A}]],[2,[{B}]],[3,[{A}]],[4,[{B}]],[5,[{A}]],[6,[{B}]]]");
        let once = format!("[[0,[{P}]],[1,[{A}]]]");
        format!(
            r#"{{"prefabs":[{{"prefabID":7,"convergence":{{"default":{{"steps":10}}}},"colliders":[{arm},{base}],
              "trajectory":{{"steps":6,"colliders":[{{"path":"arm","ordinal":0,"changes":{alt}}},{{"path":"base","ordinal":0,"changes":{once}}}]}}}}]}}"#
        )
    }

    fn library() -> (HashMap<u32, Vec<Part>>, HashMap<u32, Vec<Key>>) {
        let rest = Trs { position: v3(0.0, 0.5, 0.0), rotation: Quat::IDENTITY, scale: v3(1.0, 1.0, 1.0) };
        let part = Part { layer: 0, exclude_layers: 0, chain: vec![rest], shape: PartShape::Box { center: v3(0.0, 0.0, 0.0), size: v3(1.0, 1.0, 1.0) } };
        let keys = vec![(vec![("arm".to_owned(), 0, 1)], 0), (vec![("base".to_owned(), 0, 1)], 0)];
        (HashMap::from([(7, vec![part.clone(), part])]), HashMap::from([(7, keys)]))
    }

    #[test]
    fn the_trajectory_pairs_repeats_past_the_recording_and_round_trips() -> io::Result<()> {
        let (prefabs, keys) = library();
        let (cranes, pairs) = attach(&prefabs, &keys, &dump(10))?;
        assert_eq!(pairs, vec![(7, 2, 0)]);
        let c = &cranes[&7];
        assert_eq!((c.steps, c.period), (6, 2));
        let y = |i: u32, s: u32| c.pose(i, s).map(|ch| ch[0].position.y);
        assert_eq!([y(0, 0), y(0, 1), y(0, 6), y(0, 11), y(0, 12), y(1, 40)], [Some(0.5), Some(0.75), Some(0.875), Some(0.75), Some(0.875), Some(0.75)]);
        assert!(c.moves_at(7) && c.moves_at(2) && !c.moves_at(0));
        let (build, back) = decode(&encode("b1", &cranes))?;
        assert_eq!((build.as_str(), back), ("b1", cranes));
        Ok(())
    }

    #[test]
    fn a_period_the_default_run_contradicts_falls_back_to_step_one() -> io::Result<()> {
        let (prefabs, keys) = library();
        let (cranes, _) = attach(&prefabs, &keys, &dump(9))?;
        let c = &cranes[&7];
        assert_eq!(c.period, 0);
        assert_eq!(c.pose(0, 12).map(|ch| ch[0].position.y), Some(0.75));
        Ok(())
    }
}
