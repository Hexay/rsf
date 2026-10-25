//! `--shaders`: a census of every Material by shader. Per shader: material count, render state
//! per pass, each property (kind, attributes, default) with how many materials set it away from
//! the default, and declared keywords with how many materials enable them.

use rsf_assets::serialized::CLASS_MATERIAL;
use rsf_assets::shader::{self, PropKind, Shader, usage};
use rsf_assets::typed::Material;
use rsf_assets::{Library, Resolver, SectionId};
use std::collections::{BTreeMap, HashMap};
use std::error::Error;
use std::path::Path;

#[derive(Default)]
struct Entry {
    materials: usize,
    props: BTreeMap<String, usize>,
    keywords: BTreeMap<String, usize>,
    /// Enabled keywords the shader doesn't declare (inert leftovers).
    stray: BTreeMap<String, usize>,
    examples: Vec<String>,
    shader: Option<Shader>,
}

/// `dump`: also print every material whose lower-cased name contains it, with its active values.
pub fn run(dir: &Path, dump: Option<&str>) -> Result<(), Box<dyn Error>> {
    let lib = Library::open_dir(dir)?;
    let res = Resolver::new(&lib);
    let mut loaded: HashMap<(SectionId, i64), Result<Shader, String>> = HashMap::new();
    let mut by_name: BTreeMap<String, Entry> = BTreeMap::new();
    let (mut shader_objects, mut material_errors) = (0usize, 0usize);
    for id in res.ids() {
        let Ok(s) = res.section(id) else { continue };
        for o in &s.sf.objects {
            if o.class_id == shader::CLASS_SHADER {
                shader_objects += 1;
            }
            if o.class_id != CLASS_MATERIAL {
                continue;
            }
            let Ok(m) = s.typed::<Material>(o) else {
                material_errors += 1;
                continue;
            };
            let sh = match res.resolve(id, m.shader) {
                Ok(Some(at)) => loaded
                    .entry((at.section, at.object.path_id))
                    .or_insert_with(|| {
                        res.section(at.section)
                            .and_then(|s| shader::read(s, at.object))
                            .map_err(|e| e.to_string())
                    })
                    .as_ref()
                    .ok(),
                _ => None,
            };
            let key = sh.map_or_else(|| "<unresolved>".to_string(), |s| s.name.clone());
            let e = by_name.entry(key).or_default();
            e.materials += 1;
            if e.examples.len() < 4 {
                e.examples.push(m.name.to_string());
            }
            let Some(sh) = sh else { continue };
            if dump.is_some_and(|d| m.name.to_ascii_lowercase().contains(d)) {
                print_material(&m, sh);
            }
            for (p, _) in usage::active_properties(&m, sh) {
                *e.props.entry(p.to_string()).or_default() += 1;
            }
            for k in &m.valid_keywords {
                let bucket = if sh.keywords.iter().any(|d| d == k) {
                    &mut e.keywords
                } else {
                    &mut e.stray
                };
                *bucket.entry(k.to_string()).or_default() += 1;
            }
            e.shader.get_or_insert_with(|| sh.clone());
        }
    }
    if dump.is_some() {
        return Ok(());
    }
    let failed = loaded.values().filter(|r| r.is_err()).count();
    let mut rows: Vec<(&String, &Entry)> = by_name.iter().collect();
    rows.sort_by(|a, b| b.1.materials.cmp(&a.1.materials).then(a.0.cmp(b.0)));
    let total: usize = rows.iter().map(|r| r.1.materials).sum();
    println!(
        "{total} materials, {} shaders used ({shader_objects} Shader objects, {failed} failed to \
         read), {material_errors} materials failed to decode\n",
        rows.len()
    );
    for (name, e) in &rows {
        println!("{:>6}  {name}", e.materials);
    }
    for (name, e) in &rows {
        print_entry(name, e);
    }
    for (k, r) in &loaded {
        if let Err(err) = r {
            println!("shader {k:?}: {err}");
        }
    }
    Ok(())
}

fn print_material(m: &Material<'_>, sh: &Shader) {
    println!(
        "material '{}' ({}) queue {}",
        m.name, sh.name, m.custom_render_queue
    );
    println!("  keywords [{}]", m.valid_keywords.join(" "));
    for (p, k) in usage::active_properties(m, sh) {
        let v = match k {
            PropKind::Texture => m
                .texture(p)
                .map(|t| format!("bound scale {:?} offset {:?}", t.scale, t.offset)),
            PropKind::Color | PropKind::Vector => m.color(p).map(|c| format!("{c:?}")),
            _ => usage::float_or_default(m, sh, p).map(|f| f.to_string()),
        };
        println!("  {p} = {}", v.unwrap_or_default());
    }
}

fn kind(k: PropKind) -> &'static str {
    match k {
        PropKind::Color => "Color",
        PropKind::Vector => "Vector",
        PropKind::Float => "Float",
        PropKind::Range => "Range",
        PropKind::Texture => "Texture",
        PropKind::Int => "Int",
        PropKind::Other(_) => "?",
    }
}

fn print_entry(name: &str, e: &Entry) {
    println!("\n== {name}: {} materials", e.materials);
    println!("  e.g. {}", e.examples.join(", "));
    let Some(sh) = &e.shader else { return };
    let tags: Vec<String> = sh
        .sub_shaders
        .first()
        .map(|s| s.tags.iter().map(|(k, v)| format!("{k}={v}")).collect())
        .unwrap_or_default();
    println!(
        "  queue {} tags [{}] fallback '{}'",
        sh.queue(),
        tags.join(" "),
        sh.fallback
    );
    for (si, sub) in sh.sub_shaders.iter().enumerate() {
        for p in &sub.passes {
            let tags: Vec<String> = p.tags.iter().map(|(k, v)| format!("{k}={v}")).collect();
            println!(
                "  sub{si} pass '{}' [{}]: {}",
                p.name,
                tags.join(" "),
                p.state.summary()
            );
        }
    }
    println!("  properties (set away from default / bound):");
    for p in &sh.props {
        let mut attrs = if p.attributes.is_empty() {
            String::new()
        } else {
            format!(" [{}]", p.attributes.join("] ["))
        };
        if p.flags != 0 {
            attrs += &format!(" flags {:#x}", p.flags);
        }
        let default = match p.kind {
            PropKind::Texture => p.default_texture.clone(),
            PropKind::Color | PropKind::Vector => format!("{:?}", p.default),
            PropKind::Range => format!("{} ({}..{})", p.default[0], p.default[1], p.default[2]),
            _ => format!("{}", p.default[0]),
        };
        println!(
            "    {:>5}  {} {}{attrs} = {default}  \"{}\"",
            e.props.get(&p.name).copied().unwrap_or(0),
            p.name,
            kind(p.kind),
            p.description
        );
    }
    println!("  keywords (enabled in):");
    for k in &sh.keywords {
        println!("    {:>5}  {k}", e.keywords.get(k).copied().unwrap_or(0));
    }
    if !e.stray.is_empty() {
        let stray: Vec<String> = e.stray.iter().map(|(k, n)| format!("{k}:{n}")).collect();
        println!("  undeclared enabled keywords: {}", stray.join(" "));
    }
}
