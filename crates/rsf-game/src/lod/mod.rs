//! Distance-based LOD selection for spawned prefabs, following Rust's components (semantics in
//! `rsf_assets::lod`): each component's anchor measures the camera distance per its
//! `DistanceMode` against level thresholds the quality convars move (`scale`). Unity LODGroups
//! use Unity's screen-relative height with the camera's vertical FOV and `graphics.lodbias`.
//! HLOD masters run first and switch their child components off past their distance.

mod scale;

pub use scale::LodSettings;

use crate::prefab::{LodKind, LodSpec, Scaling, Target};
use bevy::camera::Projection;
use bevy::prelude::*;
use rsf_assets::lod::DistanceMode;

pub enum Levels {
    /// (from distance, entities shown).
    Distance(Vec<(f32, Vec<Entity>)>),
    /// (min screen-relative height, entities shown); `size` is local.
    Screen {
        size: f32,
        levels: Vec<(f32, Vec<Entity>)>,
    },
}

#[derive(Component)]
pub struct LodGroup {
    pub mode: DistanceMode,
    pub scaling: Scaling,
    pub levels: Levels,
    /// Level shown (None: culled); outer None until first evaluated.
    pub current: Option<Option<usize>>,
    /// Off because an HLOD master took over.
    pub suppressed: bool,
}

#[derive(Component)]
pub struct HlodMaster {
    pub mode: DistanceMode,
    pub distance: f32,
    pub replacement: Vec<Entity>,
    pub children: Vec<Entity>,
    pub far: Option<bool>,
}

fn distance(eye: Vec3, at: Vec3, mode: DistanceMode) -> f32 {
    let d = eye - at;
    match mode {
        DistanceMode::Xyz => d.length(),
        DistanceMode::Xz => d.x.hypot(d.z),
        DistanceMode::Y => d.y.abs(),
    }
}

/// The last level whose start distance `d` has reached; level 0 below the first.
pub fn pick_distance(froms: impl Iterator<Item = f32>, d: f32) -> usize {
    froms
        .enumerate()
        .filter(|(_, from)| d >= *from)
        .map(|(i, _)| i)
        .last()
        .unwrap_or(0)
}

/// Unity: the first level whose threshold the relative height still meets; None past the last.
pub fn pick_screen(
    heights: impl Iterator<Item = f32>,
    world_size: f32,
    d: f32,
    fov: f32,
) -> Option<usize> {
    let relative = world_size / (2.0 * d.max(1e-3) * (fov * 0.5).tan());
    heights
        .enumerate()
        .find(|(_, h)| relative >= *h)
        .map(|(i, _)| i)
}

fn show(vis: &mut Query<&mut Visibility>, entities: &[Entity], on: bool) {
    let want = if on {
        Visibility::Inherited
    } else {
        Visibility::Hidden
    };
    for e in entities {
        if let Ok(mut v) = vis.get_mut(*e) {
            v.set_if_neq(want);
        }
    }
}

pub fn select_lods(
    settings: Res<LodSettings>,
    camera: Query<(&GlobalTransform, &Projection), With<Camera3d>>,
    mut masters: Query<(&mut HlodMaster, &GlobalTransform)>,
    mut groups: Query<(&mut LodGroup, &GlobalTransform)>,
    mut vis: Query<&mut Visibility>,
) {
    let Ok((cam, projection)) = camera.single() else {
        return;
    };
    let eye = cam.translation();
    let fov = match projection {
        Projection::Perspective(p) => p.fov,
        _ => 75f32.to_radians(),
    };
    let s = *settings;
    for (mut m, at) in &mut masters {
        let far = distance(eye, at.translation(), m.mode)
            >= s.threshold(Scaling::Grow, 1, true, m.distance);
        if m.far == Some(far) {
            continue;
        }
        show(&mut vis, &m.replacement, far);
        for c in &m.children {
            if let Ok((mut g, _)) = groups.get_mut(*c) {
                g.suppressed = far;
            }
        }
        m.far = Some(far);
    }
    for (mut g, at) in &mut groups {
        let d = distance(eye, at.translation(), g.mode);
        let level = match (&g.levels, g.suppressed) {
            (_, true) => None,
            (Levels::Distance(l), _) => {
                let from = |(i, (x, e)): (usize, &(f32, Vec<Entity>))| {
                    s.threshold(g.scaling, i, e.is_empty(), *x)
                };
                Some(pick_distance(l.iter().enumerate().map(from), d))
            }
            (Levels::Screen { size, levels }, _) => {
                let size = at.scale().abs().max_element() * size;
                let d = d / s.bias.max(0.01);
                pick_screen(levels.iter().map(|x| x.0), size, d, fov)
            }
        };
        if g.current == Some(level) {
            continue;
        }
        let levels = match &g.levels {
            Levels::Distance(l) | Levels::Screen { levels: l, .. } => l,
        };
        for (i, (_, ents)) in levels.iter().enumerate() {
            if Some(i) != level {
                show(&mut vis, ents, false);
            }
        }
        if let Some((_, ents)) = level.and_then(|i| levels.get(i)) {
            show(&mut vis, ents, true);
        }
        g.current = Some(level);
    }
}

/// Spawns one entity per LOD spec under its node (placed at the spec's anchor) carrying the
/// component over the spawned node/draw entities.
pub fn spawn_lod_components(
    commands: &mut Commands,
    lods: &[LodSpec],
    nodes: &[Entity],
    draws: &[Vec<Option<Entity>>],
) {
    let entity_of = |t: &Target| match *t {
        Target::Node(n) => Some(nodes[n]),
        Target::Draw(n, d) => draws[n].get(d).copied().flatten(),
    };
    let map = |ts: &[Target]| ts.iter().filter_map(entity_of).collect::<Vec<_>>();
    let anchors: Vec<Entity> = lods
        .iter()
        .map(|l| {
            let t = Transform::from_translation(l.offset);
            commands.spawn((t, ChildOf(nodes[l.node]))).id()
        })
        .collect();
    for (l, anchor) in lods.iter().zip(&anchors) {
        let mut e = commands.entity(*anchor);
        let levels = |ls: &[(f32, Vec<Target>)]| ls.iter().map(|(x, t)| (*x, map(t))).collect();
        match &l.kind {
            LodKind::Distance(ls) => e.insert(group(l, Levels::Distance(levels(ls)))),
            LodKind::ScreenHeight { size, levels: ls } => e.insert(group(
                l,
                Levels::Screen {
                    size: *size,
                    levels: levels(ls),
                },
            )),
            LodKind::Master {
                distance,
                replacement,
                children,
            } => e.insert(HlodMaster {
                mode: l.mode,
                distance: *distance,
                replacement: map(replacement),
                children: children.iter().map(|c| anchors[*c]).collect(),
                far: None,
            }),
        };
    }
}

fn group(spec: &LodSpec, levels: Levels) -> LodGroup {
    LodGroup {
        mode: spec.mode,
        scaling: spec.scaling,
        levels,
        current: None,
        suppressed: false,
    }
}

#[cfg(test)]
mod tests {
    use super::{pick_distance, pick_screen};

    #[test]
    fn distance_levels_start_at_their_distance() {
        let froms = [0.0, 7.0, 14.0, 30.0];
        assert_eq!(pick_distance(froms.into_iter(), 3.0), 0);
        assert_eq!(pick_distance(froms.into_iter(), 7.0), 1);
        assert_eq!(pick_distance(froms.into_iter(), 29.0), 2);
        assert_eq!(pick_distance(froms.into_iter(), 500.0), 3);
        assert_eq!(
            pick_distance([1.0, 20.0].into_iter(), 0.5),
            0,
            "below the first"
        );
    }

    #[test]
    fn screen_levels_follow_unity_relative_height() {
        let fov = 75f32.to_radians();
        let h = [0.25, 0.125, 0.002];
        // Relative height of a 3 m object: 3 / (2 d tan(37.5)).
        assert_eq!(pick_screen(h.into_iter(), 3.0, 2.0, fov), Some(0));
        assert_eq!(pick_screen(h.into_iter(), 3.0, 10.0, fov), Some(1));
        assert_eq!(pick_screen(h.into_iter(), 3.0, 100.0, fov), Some(2));
        assert_eq!(pick_screen(h.into_iter(), 3.0, 2000.0, fov), None);
    }
}
