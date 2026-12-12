//! Against the user's client install (`--ignored`); each test returns early without one.

use super::*;
use crate::catalog;
use crate::serialized::{CLASS_ANIMATOR, CLASS_SKINNEDMESHRENDERER, CLASS_TRANSFORM};
use crate::typed::{
    AnimationClip, Animator, AnimatorController, Attribute, Avatar, GameObject, Mesh,
    SkinnedMeshRenderer, Transform,
};
use crate::{Library, Located, Resolver, install};
use std::collections::{HashMap, HashSet};

pub(super) type TestResult = Result<(), Box<dyn std::error::Error>>;

/// A prefab's skinned parts, with every transform's path relative to the Animator.
pub(super) struct Rig<'r> {
    pub(super) animator: Located<'r>,
    smrs: Vec<Located<'r>>,
    /// Transform path id -> path relative to the Animator ("" = its own GameObject).
    pub(super) paths: HashMap<i64, String>,
}

pub(super) fn rig<'r>(
    res: &'r Resolver<'_>,
    root: Located<'r>,
) -> Result<Rig<'r>, Box<dyn std::error::Error>> {
    let (mut animator, mut smrs, mut full) = (None, Vec::new(), Vec::new());
    let mut stack = vec![(root, String::new())];
    while let Some((at, parent_path)) = stack.pop() {
        let go: GameObject = res.typed(at)?;
        let path = if parent_path.is_empty() && full.is_empty() {
            String::new()
        } else if parent_path.is_empty() {
            go.name.to_string()
        } else {
            format!("{parent_path}/{}", go.name)
        };
        for c in &go.components {
            let Some(comp) = res.resolve(at.section, *c)? else { continue };
            match comp.object.class_id {
                CLASS_ANIMATOR => animator = Some((comp, path.clone())),
                CLASS_SKINNEDMESHRENDERER => smrs.push(comp),
                CLASS_TRANSFORM => {
                    full.push((comp.object.path_id, path.clone()));
                    let t: Transform = res.typed(comp)?;
                    for k in &t.children {
                        let Some(kt) = res.resolve(at.section, *k)? else { continue };
                        let kt: Transform = res.typed(kt)?;
                        if let Some(g) = res.resolve(at.section, kt.game_object)? {
                            stack.push((g, path.clone()));
                        }
                    }
                }
                _ => {}
            }
        }
    }
    let (animator, base) = animator.ok_or("no Animator")?;
    let paths = full
        .into_iter()
        .filter_map(|(id, p)| {
            let rel = match (p == base, base.is_empty()) {
                (true, _) => String::new(),
                (false, true) => p,
                (false, false) => p.strip_prefix(&base)?.strip_prefix('/')?.to_string(),
            };
            Some((id, rel))
        })
        .collect();
    Ok(Rig {
        animator,
        smrs,
        paths,
    })
}

fn check_skins(res: &Resolver<'_>, r: &Rig<'_>) -> TestResult {
    for at in &r.smrs {
        let smr: SkinnedMeshRenderer = res.typed(*at)?;
        let mesh_at = res.resolve(at.section, smr.mesh)?.ok_or("smr mesh")?;
        let mesh: Mesh = res.typed(mesh_at)?;
        assert_eq!(smr.bones.len(), mesh.bind_poses.len(), "{}", mesh.name);
        for b in &smr.bones {
            let t = res.resolve(at.section, *b)?.ok_or("bone")?;
            assert!(r.paths.contains_key(&t.object.path_id), "bone outside the rig");
        }
        let bytes = mesh.vertex_bytes(res.bundle(mesh_at.section))?;
        let layout = mesh.layout()?;
        let v = layout.bind(&bytes)?;
        let idx = v.attribute(Attribute::BlendIndices).ok_or("no blend indices")?;
        let max = idx.to_u32::<4>().iter().flatten().copied().max().unwrap_or(0);
        assert!((max as usize) < smr.bones.len(), "{}: index {max}", mesh.name);
        let dims = (
            v.attribute(Attribute::BlendWeight).map(|a| a.components()),
            idx.components(),
        );
        eprintln!(
            "  smr {} bones {} weights/indices dims {dims:?} variable weights {}",
            mesh.name,
            smr.bones.len(),
            mesh.variable_bone_count_weights.len()
        );
    }
    Ok(())
}

/// Streamed segments must meet the next key's value (a wrong coefficient order would not).
fn discontinuities(c: &Curves) -> (usize, usize) {
    let (mut bad, mut n) = (0, 0);
    for keys in &c.streamed {
        for w in keys.windows(2).filter(|w| w[0].time > -1e30 && w[1].time < 1e30) {
            n += 1;
            let (a, b) = (w[0].eval(w[1].time), w[1].coeff[3]);
            bad += ((a - b).abs() > 1e-3 * (1.0 + b.abs())) as usize;
        }
    }
    (bad, n)
}

fn check_animation(res: &Resolver<'_>, r: &Rig<'_>) -> TestResult {
    let a: Animator = res.typed(r.animator)?;
    let avatar_at = res.resolve(r.animator.section, a.avatar)?.ok_or("avatar")?;
    let avatar: Avatar = res.typed(avatar_at)?;
    assert!(!avatar.is_humanoid(), "{} is humanoid", avatar.name);
    let ctl_at = res.resolve(r.animator.section, a.controller)?.ok_or("controller")?;
    let ctl: AnimatorController = res.typed(ctl_at)?;
    let index = PathIndex::new(
        r.paths.iter().map(|(id, p)| (p.clone(), *id)),
        &avatar.skeleton.ids,
    );
    eprintln!("  avatar {} root {:?}", avatar.name, index.root);
    let tos: HashSet<u32> = avatar.tos.iter().map(|(k, _)| *k).collect();
    let loaded = ctl
        .clips
        .iter()
        .map(|c| {
            let at = res.resolve(ctl_at.section, *c)?.ok_or("clip")?;
            Ok(Clip::from_typed(&res.typed::<AnimationClip>(at)?)?)
        })
        .collect::<Result<Vec<_>, Box<dyn std::error::Error>>>()?;
    let lengths = loaded.iter().map(Clip::duration).collect();
    let mut anim = super::Animator::new(std::sync::Arc::new(Graph::from_typed(&ctl, lengths)));
    let mut first = Vec::new();
    anim.samples(&mut first);
    let default = first.iter().max_by(|a, b| a.weight.total_cmp(&b.weight)).ok_or("no samples")?.clip;
    let state = anim.graph.state(0, anim.current(0).ok_or("no state")?.state).name_id;
    let (mut clips, mut unresolved, mut bad, mut keys, mut outside_avatar) = (0, 0, 0, 0, 0);
    let unique: HashSet<_> = ctl.clips.iter().copied().collect();
    for (i, clip) in loaded.iter().enumerate() {
        let missing = clip.channels.iter().filter(|ch| index.get(ch.path).is_none()).count();
        outside_avatar += clip.channels.iter().filter(|ch| !tos.contains(&ch.path)).count();
        if i as u32 == default {
            assert_eq!(missing, 0, "default clip {} has unresolved paths", clip.name);
            let mut out = Vec::new();
            clip.sample(clip.time_at(0.3), &mut out);
            assert!(out.iter().all(|v| v.is_finite()), "{} samples non-finite", clip.name);
            eprintln!(
                "  default state {:?} clip {:?} {:.2}s loop {} channels {}",
                ctl.name_of(state),
                clip.name,
                clip.duration(),
                clip.looping,
                clip.channels.len()
            );
        }
        let (b, n) = discontinuities(&clip.curves);
        (clips, unresolved, bad, keys) = (clips + 1, unresolved + missing, bad + b, keys + n);
    }
    eprintln!(
        "  {}: {clips} clip refs ({} unique), channels unresolved {unresolved}, outside the \
         avatar {outside_avatar}, discontinuous segments {bad}/{keys}",
        ctl.name,
        unique.len()
    );
    assert!(bad * 1000 <= keys, "segments don't meet their next keys");
    Ok(())
}

fn with_prefabs(suffixes: &[&str]) -> TestResult {
    let Some(dir) = install::client_bundles() else {
        eprintln!("skipped: no client install");
        return Ok(());
    };
    let lib = Library::open_dir(&dir)?;
    let res = Resolver::new(&lib);
    let cat = catalog::build(&res);
    for s in suffixes {
        let (path, at) = cat.entries.iter().find(|(p, _)| p.ends_with(s)).ok_or(*s)?;
        eprintln!("{path}");
        let r = rig(&res, *at)?;
        check_skins(&res, &r)?;
        check_animation(&res, &r)?;
    }
    Ok(())
}

fn decode_count<'a, T: crate::typed::Decode<'a>>(
    s: &'a crate::Section<'_>,
    tally: &mut HashMap<&'static str, (usize, usize, usize)>,
) {
    for o in s.sf.objects.iter().filter(|o| o.class_id == T::CLASS_ID) {
        let e = tally.entry(T::NAME).or_default();
        match s.typed::<T>(o) {
            Ok(_) => e.0 += 1,
            Err(err) if err.to_string().contains("legacy clip") => e.1 += 1,
            Err(err) => {
                e.2 += 1;
                if e.2 <= 3 {
                    eprintln!("  {}: {err}", T::NAME);
                }
            }
        }
    }
}

/// Every object of the animation classes in the install goes through its typed reader.
#[test]
#[ignore = "needs the Rust client install"]
fn every_animation_object_decodes() -> TestResult {
    let Some(dir) = install::client_bundles() else {
        eprintln!("skipped: no client install");
        return Ok(());
    };
    let lib = Library::open_dir(&dir)?;
    let res = Resolver::new(&lib);
    let mut tally = HashMap::new();
    for id in res.ids().collect::<Vec<_>>() {
        let Ok(s) = res.section(id) else { continue };
        decode_count::<SkinnedMeshRenderer>(s, &mut tally);
        decode_count::<Animator>(s, &mut tally);
        decode_count::<Avatar>(s, &mut tally);
        decode_count::<AnimatorController>(s, &mut tally);
        decode_count::<AnimationClip>(s, &mut tally);
    }
    eprintln!("  (ok, legacy, failed) per class: {tally:?}");
    assert!(tally.values().all(|t| t.2 == 0), "decode failures");
    assert_eq!(tally.len(), 5);
    Ok(())
}

#[test]
#[ignore = "needs the Rust client install"]
fn bear_and_wolf_rigs_from_install() -> TestResult {
    with_prefabs(&["agents/bear/bear.prefab", "agents/wolf/wolf2.prefab"])
}
