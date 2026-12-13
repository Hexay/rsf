//! Turns prefab definitions into entities. Anything that wants a prefab (the viewer, a nested
//! reference, a network entity) is an entity with [`PendingPrefab`]; once the definition has
//! arrived, its nodes are spawned under that entity (one entity per GameObject, one child per
//! submesh), with LOD components and further pending nested prefabs.

use crate::anim::spawn::SkinSpawner;
use crate::biome_switch::BiomeChoice;
use crate::load::LoaderLink;
use crate::load::receive::PrefabDefs;
use crate::lod::spawn_lod_components;
use crate::prefab::{Draw, DrawSource, PrefabDef, Shadows};
use bevy::camera::visibility::RenderLayers;
use bevy::light::NotShadowCaster;
use bevy::prelude::*;
use std::collections::HashMap;
use std::sync::Arc;

/// Render layer of `ShadowsOnly` draws: the sun sees it, cameras don't.
pub const SHADOW_ONLY_LAYER: usize = 1;

/// Nested prefabs deeper than this are not spawned (a cycle the path check missed).
const MAX_NESTING: usize = 8;

#[derive(Resource, Clone, Copy)]
pub struct SpawnOptions {
    /// Keep vertex colours under `placeholder` (StandardMaterial multiplies them in).
    pub vertex_colors: bool,
    /// Hashed flat tints instead of mapped materials.
    pub placeholder: bool,
    /// Run LOD components (off with `--all`: everything drawn).
    pub lods: bool,
    /// Spawn nested prefabs (off with `--no-nested`).
    pub nested: bool,
    /// Play Animators' clips (off with `--no-anim`: skins stay in bind pose).
    pub animate: bool,
}

#[derive(Component)]
pub struct PendingPrefab {
    pub path: String,
    /// Paths of the prefabs this one is nested in, outermost first.
    pub chain: Vec<String>,
    pub root: RootPose,
}

/// What happens to the prefab root's own local transform.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RootPose {
    /// Kept (nested and viewed prefabs).
    Keep,
    /// The owner places the root; its scale stays (network entities).
    KeepScale,
    /// The owner places and scales the root (`.map` prefabs: World.Spawn sets localScale).
    Replace,
}

/// A spawned (or failed) prefab instance root.
#[derive(Component)]
pub struct PrefabInstance;

/// What decides whether a camera with a culling mask (the reflection probe) sees a draw.
#[derive(Component, Clone, Copy)]
pub struct UnityLayer {
    /// The GameObject's Unity layer.
    pub layer: u32,
    /// Its GameObject carries a MeshLOD.
    pub mesh_lod: bool,
}

/// The install mesh and material a draw entity renders.
#[derive(Component, Clone)]
pub struct DrawOrigin(pub Arc<DrawSource>);

#[derive(Resource, Default)]
pub struct Tints(HashMap<u64, Handle<StandardMaterial>>);

#[expect(clippy::too_many_arguments, reason = "Bevy system")]
pub fn spawn_pending_prefabs(
    mut commands: Commands,
    pending: Query<(Entity, &PendingPrefab)>,
    mut defs: ResMut<PrefabDefs>,
    link: Res<LoaderLink>,
    opts: Res<SpawnOptions>,
    mut tints: ResMut<Tints>,
    mut flat: ResMut<Assets<StandardMaterial>>,
    mut skins: SkinSpawner,
) {
    for (e, p) in &pending {
        match defs.get_or_request(&p.path, &link) {
            None => continue,
            Some(Err(_)) => {}
            Some(Ok(def)) => {
                let mut tint = |key| {
                    tints
                        .0
                        .entry(key)
                        .or_insert_with(|| flat.add(placeholder_material(key)))
                        .clone()
                };
                spawn_def(&mut commands, e, &def, p, *opts, &mut tint, &mut skins);
            }
        }
        commands
            .entity(e)
            .remove::<PendingPrefab>()
            .insert(PrefabInstance)
            .queue(mark_transform_changed);
    }
}

/// Bevy's transform propagation only walks trees marked dirty; a root whose own Transform never
/// changes leaves a subtree spawned under it later at GlobalTransform::IDENTITY.
fn mark_transform_changed(mut e: EntityWorldMut) {
    if let Some(mut t) = e.get_mut::<Transform>() {
        t.set_changed();
    }
}

fn spawn_def(
    c: &mut Commands,
    root: Entity,
    def: &PrefabDef,
    p: &PendingPrefab,
    opts: SpawnOptions,
    tint: &mut dyn FnMut(u64) -> Handle<StandardMaterial>,
    skins: &mut SkinSpawner,
) {
    let mut nodes = Vec::with_capacity(def.nodes.len());
    let mut draws = Vec::with_capacity(def.nodes.len());
    for (i, node) in def.nodes.iter().enumerate() {
        let local = match (i, p.root) {
            (0, RootPose::KeepScale) => Transform::from_scale(node.local.scale),
            (0, RootPose::Replace) => Transform::IDENTITY,
            _ => node.local,
        };
        let parent = node.parent.map_or(root, |p| nodes[p]);
        let e = c
            .spawn((
                Name::new(node.name.clone()),
                local,
                Visibility::default(),
                ChildOf(parent),
            ))
            .id();
        nodes.push(e);
        let mesh_lod = def.lods.iter().any(|l| l.node == i && l.source == "MeshLOD");
        let ds: Vec<Option<Entity>> = node
            .draws
            .iter()
            .map(|d| {
                d.skipped.is_none().then(|| {
                    let draw = spawn_draw(c, e, d, opts, tint);
                    c.entity(draw).insert(UnityLayer {
                        layer: node.layer,
                        mesh_lod,
                    });
                    draw
                })
            })
            .collect();
        draws.push(ds);
    }
    if opts.lods {
        spawn_lod_components(c, &def.lods, &nodes, &draws);
    }
    skins.attach(c, def, root, &nodes, &draws, opts.animate);
    for s in &def.biomes {
        let variants: Vec<(usize, Entity)> = s.nodes().map(|n| (n, nodes[n])).collect();
        for (_, e) in &variants {
            c.entity(*e).insert(Visibility::Hidden);
        }
        c.spawn((
            Transform::IDENTITY,
            ChildOf(nodes[s.node]),
            BiomeChoice {
                switch: s.clone(),
                variants,
            },
        ));
    }
    let mut chain = p.chain.clone();
    chain.push(def.path.clone());
    for n in def.nested.iter().filter(|_| opts.nested) {
        if chain.contains(&n.path) || chain.len() >= MAX_NESTING {
            warn!("{}: not nesting {} (cycle or too deep)", def.path, n.path);
            continue;
        }
        c.spawn((
            Transform::IDENTITY,
            Visibility::default(),
            ChildOf(nodes[n.node]),
            PendingPrefab {
                path: n.path.clone(),
                chain: chain.clone(),
                root: RootPose::Keep,
            },
        ));
    }
}

fn spawn_draw(
    c: &mut Commands,
    parent: Entity,
    d: &Draw,
    opts: SpawnOptions,
    tint: &mut dyn FnMut(u64) -> Handle<StandardMaterial>,
) -> Entity {
    let visibility = if d.lod_controlled && opts.lods {
        Visibility::Hidden
    } else {
        Visibility::Inherited
    };
    let mut e = c.spawn((
        Mesh3d(d.mesh.clone()),
        visibility,
        ChildOf(parent),
        DrawOrigin(d.source.clone()),
    ));
    match &d.material {
        Some(m) if !opts.placeholder => e.insert(MeshMaterial3d(m.clone())),
        _ => e.insert(MeshMaterial3d(tint(d.tint_key))),
    };
    if let (Some(source), false) = (&d.xlate, opts.placeholder) {
        e.insert(crate::mat_xlate::XlateDraw(source.clone()));
        if let Some(streams) = &d.xlate_skin {
            e.insert(crate::mat_xlate::skin::XlateSkin(streams.clone()));
        }
    }
    match d.shadows {
        Shadows::On => {}
        Shadows::Off => {
            e.insert(NotShadowCaster);
        }
        Shadows::Only => {
            e.insert(RenderLayers::layer(SHADOW_ONLY_LAYER));
        }
    }
    e.id()
}

/// A light, desaturated tint per Unity material so submeshes are told apart.
fn placeholder_material(key: u64) -> StandardMaterial {
    let hue = (key % 360) as f32;
    StandardMaterial {
        base_color: Color::hsl(hue, 0.35, 0.65),
        perceptual_roughness: 0.8,
        ..default()
    }
}
