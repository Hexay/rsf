//! A prefab's GameObject / RectTransform hierarchy and components out of the install's bundles.

use std::collections::HashMap;
use std::io;

use rsf_assets::serialized::{CLASS_GAMEOBJECT, CLASS_MONOBEHAVIOUR, CLASS_TRANSFORM};
use rsf_assets::typed::GameObject;
use rsf_assets::{AssetRef, Located, Resolver, SectionId, Value, behaviour};
use serde_json::{Map, Value as Json, json};

use crate::assets::{AssetCache, Handles};
use crate::model::{PComp, PNode, Port, Prefab, Rt, Stats};
use crate::ported::{STYLE_ASSET, native_class, port_of};
use crate::value::{Convert, Target};

pub const CLASS_CANVAS: i32 = 223;
pub const CLASS_RECT_TRANSFORM: i32 = 224;
const CLASS_CANVAS_GROUP: i32 = 225;
const RENDER_MODE_WORLD_SPACE: i64 = 2;

const HEADER: [&str; 3] = ["m_GameObject", "m_Enabled", "m_Script"];

/// A MonoScript's (`Namespace.Class`, assembly without `.dll`).
type Script = Option<(String, String)>;

pub struct Loader<'r, 'l> {
    res: &'r Resolver<'l>,
    scripts: HashMap<(SectionId, AssetRef), Script>,
    assets: AssetCache,
}

struct Raw<'r> {
    parent: Option<usize>,
    name: String,
    active: bool,
    rt: Rt,
    comps: Vec<Located<'r>>,
}

fn xy(v: Option<&Value<'_>>, default: f32) -> [f32; 2] {
    ["x", "y"].map(|axis| v.and_then(|v| v.get(axis)).and_then(Value::as_f64).map_or(default, |f| f as f32))
}

fn script_of<'l>(res: &Resolver<'l>, scripts: &mut HashMap<(SectionId, AssetRef), Script>, section: SectionId, script: AssetRef) -> Script {
    scripts
        .entry((section, script))
        .or_insert_with(|| {
            let at = res.resolve(section, script).ok().flatten()?;
            let name = behaviour::script_name(res, at).ok()?;
            let v = res.section(at.section).ok()?.read(at.object).ok()?;
            let assembly = v.get("m_AssemblyName").and_then(Value::as_str).unwrap_or("");
            Some((name, assembly.trim_end_matches(".dll").to_string()))
        })
        .clone()
}

impl<'r, 'l> Loader<'r, 'l> {
    pub fn new(res: &'r Resolver<'l>) -> Self {
        Self { res, scripts: HashMap::new(), assets: AssetCache::default() }
    }

    fn components(&self, go: Located<'r>) -> io::Result<(String, bool, Vec<Located<'r>>)> {
        let g: GameObject = self.res.typed(go).map_err(io::Error::other)?;
        let mut comps = Vec::new();
        for c in &g.components {
            if let Some(at) = self.res.resolve(go.section, *c)? {
                comps.push(at);
            }
        }
        Ok((g.name.into_owned(), g.is_active, comps))
    }

    /// A UI prefab root: its transform is a RectTransform, or it carries a Canvas.
    pub fn is_ui_root(&self, go: Located<'r>) -> bool {
        self.components(go).is_ok_and(|(_, _, comps)| comps.iter().any(|c| matches!(c.object.class_id, CLASS_RECT_TRANSFORM | CLASS_CANVAS)))
    }

    /// Pre-order from `root`, ids from `first`; `index` gets every object of the hierarchy.
    fn walk(&self, root: Located<'r>, first: usize, index: &mut HashMap<i64, Target>, stats: &mut Stats) -> io::Result<Vec<Raw<'r>>> {
        let section = self.res.section(root.section)?;
        let mut raws = Vec::new();
        let mut stack = vec![(root, None)];
        while let Some((go, parent)) = stack.pop() {
            let id = first + raws.len();
            let (name, active, mut comps) = self.components(go)?;
            index.insert(go.object.path_id, Target::GameObject);
            let at = comps.iter().position(|c| matches!(c.object.class_id, CLASS_TRANSFORM | CLASS_RECT_TRANSFORM));
            let transform = at.map(|i| comps.remove(i)).ok_or_else(|| io::Error::other(format!("{name}: no transform")))?;
            index.insert(transform.object.path_id, Target::Node(id));
            for (i, c) in comps.iter().enumerate() {
                index.insert(c.object.path_id, Target::Comp(id, i));
            }
            let t = section.read(transform.object)?;
            let rect = transform.object.class_id == CLASS_RECT_TRANSFORM;
            stats.plain_transforms += usize::from(!rect);
            let rotation = t.get("m_LocalRotation");
            stats.rotated += usize::from(["x", "y", "z"].iter().any(|a| rotation.and_then(|r| r.get(a)).and_then(Value::as_f64).is_some_and(|f| f != 0.0)));
            let rt = Rt {
                anchor_min: xy(t.get("m_AnchorMin"), 0.5),
                anchor_max: xy(t.get("m_AnchorMax"), 0.5),
                pivot: xy(t.get("m_Pivot"), 0.5),
                size_delta: xy(t.get("m_SizeDelta"), 0.0),
                anchored_position: xy(t.get(if rect { "m_AnchoredPosition" } else { "m_LocalPosition" }), 0.0),
                local_scale: xy(t.get("m_LocalScale"), 1.0),
            };
            let kids = t.get("m_Children").and_then(Value::as_array).unwrap_or(&[]);
            for kid in kids.iter().rev() {
                let Some(kid) = kid.as_pptr().and_then(|path| self.res.object(root.section, path).transpose()) else { continue };
                let child = section.read(kid?)?;
                let Some(Value::Pptr(0, go_id)) = child.get("m_GameObject") else { continue };
                if let Some(object) = self.res.object(root.section, *go_id)? {
                    stack.push((Located { section: root.section, object }, Some(id)));
                }
            }
            raws.push(Raw { parent, name, active, rt, comps });
        }
        Ok(raws)
    }

    pub fn load(&mut self, path: &str, root: Located<'r>) -> io::Result<Prefab> {
        let host = !self.components(root)?.2.iter().any(|c| c.object.class_id == CLASS_CANVAS);
        let (mut index, mut stats, mut styles) = (HashMap::new(), Stats::default(), Vec::new());
        let raws = self.walk(root, usize::from(host), &mut index, &mut stats)?;
        let (res, section) = (self.res, self.res.section(root.section)?);
        let mut style_ids: HashMap<(SectionId, i64), usize> = HashMap::new();
        let (mut nodes, mut world) = (Vec::new(), false);
        if host {
            nodes.push(host_node());
        }
        for raw in raws {
            let mut comps = Vec::new();
            for c in &raw.comps {
                let (scripts, assets) = (&mut self.scripts, &mut self.assets);
                let mut outside = |file: i32, id: i64| -> (Json, String) {
                    let Some(at) = res.resolve(root.section, AssetRef { file_id: file, path_id: id }).ok().flatten() else {
                        return (json!(-1), "outside: built-in or missing".to_string());
                    };
                    if let Some((json, what)) = assets.reference(res, at) {
                        return (json, what.to_string());
                    }
                    let script = (at.object.class_id == CLASS_MONOBEHAVIOUR).then(|| behaviour::header(res.section(at.section).ok()?, at.object).ok()).flatten();
                    let name = script.and_then(|(_, s)| script_of(res, scripts, at.section, s)).map(|(name, _)| name);
                    if name.as_deref() != Some(STYLE_ASSET) {
                        let what = if at.object.class_id == CLASS_GAMEOBJECT { "another prefab's object".to_string() } else { native_class(at.object.class_id) };
                        return (json!(-1), format!("outside: {what}"));
                    }
                    let slot = *style_ids.entry((at.section, id)).or_insert_with(|| {
                        let fields = res.section(at.section).ok().and_then(|s| s.read(at.object).ok());
                        let mut none = |_: i32, _: i64| (json!(-1), String::new());
                        let mut ignored = Default::default();
                        styles.push(fields.map_or(Json::Null, |f| Convert { index: &HashMap::new(), outside: &mut none, refs: &mut ignored }.value(&f)));
                        styles.len() - 1
                    });
                    (json!(slot), "StyleAsset".to_string())
                };
                let mut convert = Convert { index: &index, outside: &mut outside, refs: &mut stats.refs };
                let (mut enabled, mut fields) = (true, Map::new());
                let (script, assembly) = match c.object.class_id {
                    CLASS_MONOBEHAVIOUR => {
                        let (on, script) = behaviour::header(section, c.object)?;
                        enabled = on;
                        if let Value::Map(m) = section.read(c.object)? {
                            fields = m.iter().filter(|(k, _)| !HEADER.contains(&k.as_str())).map(|(k, v)| (k.clone(), convert.value(v))).collect();
                        }
                        script_of(res, &mut self.scripts, c.section, script).unwrap_or_else(|| ("<unresolved script>".to_string(), String::new()))
                    }
                    id @ (CLASS_CANVAS | CLASS_CANVAS_GROUP) => {
                        let v = section.read(c.object)?;
                        let flag = |name: &str| v.get(name).and_then(Value::as_i64).is_none_or(|i| i != 0);
                        enabled = flag("m_Enabled");
                        if id == CLASS_CANVAS_GROUP {
                            fields.insert("interactable".to_string(), json!(flag("m_Interactable")));
                            fields.insert("ignoreParentGroups".to_string(), json!(v.get("m_IgnoreParentGroups").and_then(Value::as_i64).is_some_and(|i| i != 0)));
                        } else if nodes.is_empty() {
                            world = v.get("m_RenderMode").and_then(Value::as_i64) == Some(RENDER_MODE_WORLD_SPACE);
                        }
                        (native_class(id), String::new())
                    }
                    id => (native_class(id), String::new()),
                };
                let port = port_of(&script);
                if port == Port::Opaque {
                    if c.object.class_id == CLASS_MONOBEHAVIOUR && !stats.shapes.contains_key(&script) {
                        stats.shapes.insert(script.clone(), crate::value::shapes(&section.read(c.object)?, &HEADER));
                    }
                    fields.clear();
                }
                let class = script.rsplit('.').next().unwrap_or("").to_string();
                comps.push(PComp { class, script, assembly, enabled, port, fields, text: None });
            }
            nodes.push(PNode { parent: raw.parent.or(host.then_some(0)), name: raw.name, active: raw.active, rt: raw.rt, comps });
        }
        if !host {
            // A canvas root's scale is the Canvas's to write (zero in most files): the replay sets it per screen.
            nodes[0].rt.local_scale = [1.0; 2];
        }
        let mut prefab = Prefab { path: path.to_string(), nodes, host, world, styles, sprites: Vec::new(), textures: Vec::new(), handles: Handles::default(), canvas_sorting: Vec::new(), stats };
        prefab.canvas_sorting = crate::draw::canvas_sorting(&prefab);
        crate::assets::bind(&mut prefab, &self.assets);
        crate::settle::settle(&mut prefab);
        Ok(prefab)
    }
}

fn host_node() -> PNode {
    let rt = Rt { anchor_min: [0.5; 2], anchor_max: [0.5; 2], pivot: [0.5; 2], size_delta: [0.0; 2], anchored_position: [0.0; 2], local_scale: [1.0; 2] };
    let canvas = PComp { class: "Canvas".to_string(), script: "Canvas".to_string(), assembly: String::new(), enabled: true, port: Port::Ui, fields: Map::new(), text: None };
    PNode { parent: None, name: "$host".to_string(), active: true, rt, comps: vec![canvas] }
}
