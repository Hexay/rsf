//! The player's install as the loader needs it: every bundle mapped, the prefab catalog built, and the UI
//! roots found. rsf-assets' catalog walks plain Transforms only, so a UI prefab (a RectTransform root) is
//! mostly outside it: this walks every section's parentless RectTransforms itself.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::io;

use rsf_assets::catalog::{self, Catalog};
use rsf_assets::manifest::short_name;
use rsf_assets::object::read_pruned;
use rsf_assets::typed::GameObject;
use rsf_assets::{Library, Located, Resolver};

use crate::read::{CLASS_RECT_TRANSFORM, Loader};

/// Runs `f` over the client install; `None` when there is none on this machine.
pub fn with_install<T>(f: impl FnOnce(&Resolver<'_>, &Catalog<'_>) -> T) -> io::Result<Option<T>> {
    let Some(dir) = rsf_assets::install::client_bundles() else { return Ok(None) };
    let lib = Library::open_dir(&dir)?;
    let res = Resolver::new(&lib);
    let cat = catalog::build(&res);
    Ok(Some(f(&res, &cat)))
}

pub struct UiRoots<'r> {
    /// Unique name → root GameObject, sorted. The name is the prefab's project path when the catalog or the
    /// manifest knows it, else `<section>/<object name>`.
    pub roots: Vec<(String, Located<'r>)>,
    /// How many came from where: "catalog" (a Canvas on a catalog prefab's root), else by section kind.
    pub sources: BTreeMap<String, usize>,
}

impl<'r> UiRoots<'r> {
    pub fn find(&self, name: &str) -> Option<Located<'r>> {
        self.roots.binary_search_by(|(n, _)| n.as_str().cmp(name)).ok().map(|i| self.roots[i].1)
    }
}

/// A section's kind, for the source count: the name without its hash or number.
fn kind_of(section: &str) -> String {
    let name = section.split(['-', '.']).take(2).collect::<Vec<_>>().join("-");
    if name.starts_with("CAB") { "CAB (asset bundle)".to_string() } else { name }
}

/// Every UI root of the install: the GameObject of each RectTransform with no parent or a plain Transform
/// for one, and each catalog prefab whose root carries a Canvas.
pub fn ui_roots<'r>(res: &'r Resolver<'_>, cat: &Catalog<'r>, loader: &Loader<'r, '_>) -> UiRoots<'r> {
    let by_object: HashMap<_, &str> = cat.entries.iter().map(|(path, at)| ((at.section, at.object.path_id), path.as_str())).collect();
    let mut stems: HashMap<String, Vec<&String>> = HashMap::new();
    for path in cat.manifest.pool.values() {
        stems.entry(short_name(&path.to_ascii_lowercase())).or_default().push(path);
    }
    let (mut found, mut sources) = (Vec::new(), BTreeMap::new());
    let mut seen = HashSet::new();
    for id in res.ids() {
        let Ok(section) = res.section(id) else { continue };
        let object_name = |go: i64| Some(res.typed::<GameObject>(Located { section: id, object: res.object(id, go).ok()?? }).ok()?.name.into_owned());
        // A top-level object by its project path when the catalog or the manifest gives one.
        let top_name = |go: i64| {
            let name = object_name(go)?;
            let lower = name.to_ascii_lowercase();
            Some(match (by_object.get(&(id, go)), stems.get(&lower).map(Vec::as_slice)) {
                (Some(path), _) => (*path).to_string(),
                _ if lower.ends_with(".prefab") => lower,
                (None, Some([path])) => path.to_ascii_lowercase(),
                _ => format!("{}/{name}", res.name(id)),
            })
        };
        let links = |path: i64| {
            let t = read_pruned(&section.data, &section.sf, res.object(id, path).ok()??, &["m_Children"]).ok()?;
            Some((t.get("m_Father")?.as_pptr()?, t.get("m_GameObject")?.as_pptr()?))
        };
        for o in section.sf.objects.iter().filter(|o| o.class_id == CLASS_RECT_TRANSFORM) {
            let Some((father, go)) = links(o.path_id) else { continue };
            let island = father != 0;
            if island && res.object(id, father).ok().flatten().is_none_or(|f| f.class_id == CLASS_RECT_TRANSFORM) {
                continue;
            }
            // An island: UI under a plain Transform (a world canvas on an entity), named after the object on top.
            let name = if island {
                let mut top = (father, 0);
                while let Some(up) = links(top.0) {
                    top = up;
                    if up.0 == 0 {
                        break;
                    }
                }
                top_name(top.1).zip(object_name(go)).map(|(top, name)| format!("{top}//{name}"))
            } else {
                top_name(go)
            };
            let (Some(name), Ok(Some(object))) = (name, res.object(id, go)) else { continue };
            seen.insert((id, go));
            *sources.entry(if island { "under a plain Transform".to_string() } else { kind_of(res.name(id)) }).or_default() += 1;
            found.push((name, Located { section: id, object }));
        }
    }
    for (path, at) in &cat.entries {
        if !seen.contains(&(at.section, at.object.path_id)) && loader.is_ui_root(*at) {
            *sources.entry("catalog".to_string()).or_default() += 1;
            found.push((path.clone(), *at));
        }
    }
    found.sort_by(|a, b| a.0.cmp(&b.0).then(a.1.object.path_id.cmp(&b.1.object.path_id)));
    // Two roots of one name (a prefab baked into several scenes): the later ones carry their path id.
    let mut names = HashSet::new();
    for (name, at) in &mut found {
        if !names.insert(name.clone()) {
            *name = format!("{name}#{}", at.object.path_id);
        }
    }
    found.sort_by(|a, b| a.0.cmp(&b.0));
    UiRoots { roots: found, sources }
}
