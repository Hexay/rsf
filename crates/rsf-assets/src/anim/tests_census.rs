//! Binding-rule census over every Animator in the install (`--ignored`): the avatar-root rule
//! against the old exact-then-unique-suffix heuristic. docs/client/ANIMATION.md "Binding rule".

use super::*;
use crate::serialized::{CLASS_ANIMATOR, CLASS_TRANSFORM};
use crate::typed::{
    AnimationClip, Animator, AnimatorController, Avatar, Decode, GameObject, Transform,
};
use crate::{AssetRef, Library, Located, Resolver, SectionId, Value, install};
use std::collections::{BTreeSet, HashMap, HashSet};

type TestResult = Result<(), Box<dyn std::error::Error>>;
type Res<T> = Result<T, Box<dyn std::error::Error>>;

const CLASS_OVERRIDE_CONTROLLER: i32 = 221;

/// Transform paths relative to `go` ("" = itself); UI (RectTransform) subtrees are not walked.
fn subtree(res: &Resolver<'_>, go: Located<'_>) -> Res<Vec<String>> {
    let (mut out, mut stack) = (Vec::new(), vec![(go, String::new())]);
    while let Some((at, path)) = stack.pop() {
        let g: GameObject = res.typed(at)?;
        for c in &g.components {
            let Some(t) = res.resolve(at.section, *c)? else { continue };
            if t.object.class_id != CLASS_TRANSFORM {
                continue;
            }
            let t: Transform = res.typed(t)?;
            for k in &t.children {
                let Some(kt) = res.resolve(at.section, *k)? else { continue };
                if kt.object.class_id != CLASS_TRANSFORM {
                    continue;
                }
                let kt: Transform = res.typed(kt)?;
                let Some(kg) = res.resolve(at.section, kt.game_object)? else { continue };
                let name = res.typed::<GameObject>(kg)?.name.to_string();
                let p = if path.is_empty() { name } else { format!("{path}/{name}") };
                stack.push((kg, p));
            }
        }
        out.push(path);
    }
    Ok(out)
}

/// The previous rule: exact path under the Animator, else a unique `/`-suffix of one.
fn suffix_rule(paths: &[String], hash: u32) -> Result<Option<&str>, ()> {
    if let Some(p) = paths.iter().find(|p| crc32(p) == hash) {
        return Ok(Some(p));
    }
    let mut hits = paths
        .iter()
        .filter(|p| p.match_indices('/').any(|(i, _)| crc32(&p[i + 1..]) == hash));
    match (hits.next(), hits.next()) {
        (Some(p), None) => Ok(Some(p)),
        (None, _) => Ok(None),
        _ => Err(()),
    }
}

/// Clip refs of a controller, or of an override controller's base plus its overrides.
fn clip_refs<'r>(res: &'r Resolver<'_>, at: Located<'r>) -> Res<Option<(Located<'r>, Vec<AssetRef>)>> {
    match at.object.class_id {
        AnimatorController::CLASS_ID => Ok(Some((at, res.typed::<AnimatorController>(at)?.clips))),
        CLASS_OVERRIDE_CONTROLLER => {
            let v = res.section(at.section)?.read(at.object)?;
            let Some(base) = v.get("m_Controller").and_then(Value::as_asset_ref) else {
                return Ok(None);
            };
            let Some(base) = res.resolve(at.section, base)? else { return Ok(None) };
            let Some((_, mut refs)) = clip_refs(res, base)? else { return Ok(None) };
            let pairs = v.path("m_Clips").and_then(Value::as_array).unwrap_or(&[]);
            refs.extend(pairs.iter().filter_map(|p| p.get("m_OverrideClip")?.as_asset_ref()));
            Ok(Some((at, refs)))
        }
        _ => Ok(None),
    }
}

#[derive(Debug, Default)]
struct Tally {
    animators: usize,
    no_avatar: usize,
    humanoid: usize,
    no_controller: usize,
    generic: usize,
    rerooted: usize,
    suffix_animators: usize,
    hashes: usize,
    exact: usize,
    suffix_used: usize,
    ambiguous: usize,
    old_only: usize,
    new_only: usize,
    both_differ: usize,
}

#[test]
#[ignore = "needs the Rust client install"]
fn binding_rule_census() -> TestResult {
    let Some(dir) = install::client_bundles() else {
        eprintln!("skipped: no client install");
        return Ok(());
    };
    let lib = Library::open_dir(&dir)?;
    let res = Resolver::new(&lib);
    let mut t = Tally::default();
    let mut clips: HashMap<(SectionId, i64), Vec<u32>> = HashMap::new();
    let (mut avatars, mut roots, mut shown) = (HashSet::new(), BTreeSet::new(), 0);
    for id in res.ids().collect::<Vec<_>>() {
        let Ok(s) = res.section(id) else { continue };
        for o in s.sf.objects.iter().filter(|o| o.class_id == CLASS_ANIMATOR) {
            t.animators += 1;
            let a: Animator = s.typed(o)?;
            let Some(av_at) = res.resolve(id, a.avatar)? else {
                t.no_avatar += 1;
                continue;
            };
            let av: Avatar = res.typed(av_at)?;
            if av.is_humanoid() {
                t.humanoid += 1;
                continue;
            }
            let ctl = match res.resolve(id, a.controller)? {
                Some(c) => clip_refs(&res, c)?,
                None => None,
            };
            let (Some((ctl_at, refs)), Some(go)) = (ctl, res.resolve(id, a.game_object)?) else {
                t.no_controller += 1;
                continue;
            };
            t.generic += 1;
            avatars.insert((av_at.section, av_at.object.path_id));
            let mut hashes = HashSet::new();
            for c in refs {
                let Some(cat) = res.resolve(ctl_at.section, c)? else { continue };
                let ch = clips.entry((cat.section, cat.object.path_id)).or_insert_with(|| {
                    res.typed::<AnimationClip>(cat)
                        .ok()
                        .and_then(|c| Clip::from_typed(&c).ok())
                        .map(|c| c.channels.iter().map(|ch| ch.path).collect())
                        .unwrap_or_default()
                });
                hashes.extend(ch.iter().copied());
            }
            let paths = subtree(&res, go)?;
            let index = PathIndex::new(paths.iter().map(|p| (p.clone(), p.as_str())), &av.skeleton.ids);
            if !index.root.is_empty() {
                t.rerooted += 1;
                roots.insert(format!("{} -> {:?}", av.name, index.root));
            }
            let mut used = false;
            for h in hashes {
                t.hashes += 1;
                let new = index.get(h);
                let exact = paths.iter().any(|p| crc32(p) == h);
                t.exact += exact as usize;
                let old = suffix_rule(&paths, h);
                t.ambiguous += old.is_err() as usize;
                let old = old.unwrap_or(None);
                if !exact && old.is_some() {
                    t.suffix_used += 1;
                    used = true;
                }
                match (old, new) {
                    (Some(_), None) => t.old_only += 1,
                    (None, Some(_)) => t.new_only += 1,
                    (Some(a), Some(b)) if a != b => t.both_differ += 1,
                    _ => continue,
                }
                if shown < 8 {
                    shown += 1;
                    eprintln!(
                        "  differ {:?} root {:?}: {h:08x} old {old:?} new {new:?}",
                        av.name, index.root
                    );
                }
            }
            t.suffix_animators += used as usize;
        }
    }
    eprintln!("  {t:#?}\n  distinct generic avatars bound: {}", avatars.len());
    eprintln!("  re-rooted avatars: {roots:#?}");
    assert_eq!(t.both_differ, 0, "the two rules bind one path to different transforms");
    Ok(())
}
