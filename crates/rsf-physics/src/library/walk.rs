//! Reading prefab hierarchies out of the install's bundles: the GameObject index, object reads and
//! mesh decoding (the walk itself: `walk_prefab`), over rsf-assets' mmap [`Resolver`]. The join
//! rules follow rust-map-explorer's `corpus.rs`.

use std::collections::{HashMap, HashSet};
use std::io;

use rsf_assets::builtin::BuiltinMesh;
use rsf_assets::{AssetRef, Library, Resolver, SectionId, Value, mesh};

use super::components::{CLASS_GAMEOBJECT, CLASS_PHYSICS_MATERIAL};
use super::{PartShape, Trs};
use crate::math::{Vec3, v3};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(super) struct Site {
    section: SectionId,
    path_id: i64,
    /// A `unity default resources` mesh by `path_id` (`section` is then the first one's).
    builtin: bool,
}

impl Site {
    pub(super) fn with_path_id(self, path_id: i64) -> Site {
        Site { path_id, ..self }
    }

    pub(super) fn path_id(self) -> i64 {
        self.path_id
    }
}

pub(super) struct Sources<'a> {
    res: Resolver<'a>,
    /// Section by exact node name; the first parsed one wins and unparsable ones are absent.
    by_cab: HashMap<&'a str, SectionId>,
    builtin: HashMap<i64, &'a BuiltinMesh>,
    first: Option<SectionId>,
}

const DEFAULT_RESOURCES: &str = "library/unity default resources";

/// A collider found by the walk; meshes still name their asset rather than a library index.
pub(super) struct RawPart {
    pub layer: u8,
    pub exclude_layers: i32,
    pub chain: Vec<Trs>,
    pub shape: PartShape,
    pub mesh: Option<Site>,
    pub kind: RawKind,
    /// `Collider.sharedMaterial` (`m_Material`); `None` = the default material.
    pub material: Option<Site>,
    /// Indices into the walk's destroyers whose GameObject holds this collider's.
    pub destroyers: Vec<u16>,
    /// `ColliderLibrary::reroot_level`: the chain length down to the first `BaseEntity`
    /// GameObject below the root, 0 for none.
    pub entity: u8,
    /// Under a `Door`'s closed collider root (1) or busy one (2); 0 elsewhere.
    pub door: u8,
    /// `door_poses`' exact key: a `Level` per GameObject from the root's child down; then the
    /// collider's place among the GameObject's kept colliders in `m_Component` order (`u8::MAX`:
    /// not a collider component of its own).
    pub key: (Vec<Level>, u8),
    pub order: super::creation_order::CreationKey,
    /// The innermost `BiomeVisuals` variant holding it: (switch, variant) of the walk's switches.
    pub biome: Option<(u16, u8)>,
}

/// The walk's `BiomeVisuals` switches and the solids of their inactive variants (not in the
/// walk's part list: a placement wakes at most one variant per switch).
#[derive(Default)]
pub(super) struct BiomeWalk {
    pub switches: Vec<super::biome_visuals::BiomeSwitch>,
    pub variant_parts: Vec<RawPart>,
}

/// A GameObject's name, how many earlier siblings share it, and how many siblings share it in all
/// (so a stripped same-named sibling changes the key rather than shifting it).
pub(super) type Level = (String, u16, u16);

#[derive(Clone, Debug, PartialEq)]
pub(super) enum RawKind {
    Solid,
    /// A `TerrainCollisionTrigger` volume.
    TerrainIgnore,
    /// A Prevent_Building collider (a trigger, or a copy of a solid); its `PreventBuildingMonumentTag`'s monument display name
    /// ("" without a tag or an attached monument) and its `ColliderInfo.flags`.
    PreventBuilding(super::PreventTag),
    /// An enabled trigger collider (the `TRIG` sidecar, `library::triggers`).
    Trigger,
    /// A `WaterVisibilityTrigger`'s collider (the `.wvis` sidecar, `library::water_ignores`).
    WaterIgnore,
}

#[derive(Default, Debug, Clone, Copy)]
pub struct Skipped {
    pub inactive_objects: usize,
    pub disabled: usize,
    pub triggers: usize,
    pub null_meshes: usize,
    pub realmed: usize,
}

impl<'a> Sources<'a> {
    /// Parses every section up front, warning about (and then ignoring) any that fail.
    pub(super) fn parse_all(lib: &'a Library, builtin: &'a [BuiltinMesh]) -> Sources<'a> {
        let res = Resolver::new(lib);
        let mut by_cab = HashMap::new();
        for id in res.ids() {
            match res.section(id) {
                Ok(_) => {
                    by_cab.entry(res.name(id)).or_insert(id);
                }
                Err(e) => eprintln!("warning: section did not parse: {e}"),
            }
        }
        let first = res.ids().next();
        let builtin = builtin.iter().map(|m| (m.path_id, m)).collect();
        Sources { res, by_cab, builtin, first }
    }

    /// Every GameObject whose lowercased name is in `wanted`, in bundle, section and object order.
    pub(super) fn index_names(&self, wanted: &HashSet<String>) -> HashMap<String, Vec<Site>> {
        let mut out: HashMap<String, Vec<Site>> = HashMap::new();
        for id in self.res.ids() {
            let Ok(section) = self.res.section(id) else {
                continue;
            };
            for o in section
                .sf
                .objects
                .iter()
                .filter(|o| o.class_id == CLASS_GAMEOBJECT)
            {
                let Ok(v) = section.read(o) else {
                    continue;
                };
                let Some(name) = v.get("m_Name").and_then(Value::as_str) else {
                    continue;
                };
                let lower = name.to_lowercase();
                if wanted.contains(&lower) {
                    out.entry(lower).or_default().push(Site {
                        section: id,
                        path_id: o.path_id,
                        builtin: false,
                    });
                }
            }
        }
        out
    }

    /// Every object of `class`, in bundle, section and object order.
    pub(super) fn of_class(&self, class: i32) -> Vec<Site> {
        let sections = self.res.ids().filter_map(|id| Some((id, self.res.section(id).ok()?)));
        sections.flat_map(|(section, s)| s.sf.objects.iter().filter(move |o| o.class_id == class).map(move |o| Site { section, path_id: o.path_id, builtin: false })).collect()
    }

    /// A GameObject's `m_Name` ("" when unreadable).
    pub(super) fn name(&self, go: Site) -> String {
        self.read(go).and_then(|(_, v)| v.get("m_Name").and_then(Value::as_str).map(str::to_owned)).unwrap_or_default()
    }

    pub(super) fn read(&self, site: Site) -> Option<(i32, Value<'_>)> {
        if site.builtin {
            return None;
        }
        let o = self.res.object(site.section, site.path_id).ok()??;
        let v = self.res.section(site.section).ok()?.read(o).ok()?;
        Some((o.class_id, v))
    }

    /// Where a reference made from `site` points: `file_id` 0 is the same section, otherwise an
    /// external named by CAB id or (assetscenes) by section name.
    pub(super) fn locate(&self, site: Site, r: AssetRef) -> Option<Site> {
        if r.file_id == 0 {
            return Some(site.with_path_id(r.path_id));
        }
        let sf = &self.res.section(site.section).ok()?.sf;
        let external = sf.externals.get(r.file_id as usize - 1)?;
        if external.starts_with("Library/") || external.starts_with("Resources/") {
            return None;
        }
        let &section = self.by_cab.get(external.rsplit('/').next()?)?;
        Some(Site {
            section,
            path_id: r.path_id,
            builtin: false,
        })
    }

    /// `locate` for a mesh reference, which may also name a built-in mesh (`unity default resources`).
    pub(super) fn locate_mesh(&self, site: Site, r: AssetRef) -> Option<Site> {
        let sf = &self.res.section(site.section).ok()?.sf;
        let builtin = r.file_id != 0
            && sf.externals.get(r.file_id as usize - 1).is_some_and(|x| x.eq_ignore_ascii_case(DEFAULT_RESOURCES))
            && self.builtin.contains_key(&r.path_id);
        if builtin {
            return Some(Site { section: self.first?, path_id: r.path_id, builtin: true });
        }
        self.locate(site, r)
    }

    /// A MonoBehaviour's script class (`Namespace.Class`), through its `m_Script` MonoScript.
    pub(super) fn script(&self, site: Site, v: &Value<'_>) -> Option<String> {
        let r = v.get("m_Script")?.as_asset_ref()?;
        let at = self.res.resolve(site.section, r).ok()??;
        rsf_assets::behaviour::script_name(&self.res, at).ok()
    }

    /// A `PhysicsMaterial` asset's values.
    pub(super) fn material(&self, site: Site) -> Option<super::PhysMaterial> {
        let (CLASS_PHYSICS_MATERIAL, v) = self.read(site)? else { return None };
        let f = |k: &str| v.get(k).and_then(Value::as_f64).map(|x| x as f32);
        let u = |k: &str| v.get(k).and_then(Value::as_i64).unwrap_or(0) as u8;
        Some(super::PhysMaterial {
            static_friction: f("m_StaticFriction")?,
            dynamic_friction: f("m_DynamicFriction")?,
            bounciness: f("m_Bounciness")?,
            friction_combine: u("m_FrictionCombine"),
            bounce_combine: u("m_BounceCombine"),
        })
    }

    /// A `PhysicsMaterial` asset's lower-case name.
    pub(super) fn material_name(&self, site: Site) -> Option<String> {
        let (CLASS_PHYSICS_MATERIAL, v) = self.read(site)? else { return None };
        Some(v.get("m_Name")?.as_str()?.to_lowercase())
    }

    /// The mesh's positions and every submesh's triangles, rebased.
    pub(super) fn mesh(&self, site: Site) -> io::Result<(Vec<Vec3>, Vec<u32>)> {
        if let Some(m) = self.builtin.get(&site.path_id).filter(|_| site.builtin) {
            return Ok((m.positions.iter().map(|p| v3(p[0], p[1], p[2])).collect(), m.indices.clone()));
        }
        let (_, v) = self.read(site).ok_or_else(|| {
            io::Error::new(io::ErrorKind::NotFound, "no mesh object at that site")
        })?;
        let data = mesh::vertex_bytes(self.res.bundle(site.section), &v)?;
        let mesh = mesh::parse(&v, &data)?;
        let positions = mesh
            .positions
            .iter()
            .map(|p| v3(p[0], p[1], p[2]))
            .collect();
        let indices = mesh
            .submeshes
            .iter()
            .flat_map(|s| mesh.triangles(s))
            .collect();
        Ok((positions, indices))
    }
}
