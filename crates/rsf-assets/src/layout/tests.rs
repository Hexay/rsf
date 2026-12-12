use super::{Field, Kind, Layouts, TreeField, mismatch, own_fields, script_trees};
use crate::install;
use crate::resolve::{Library, Resolver};
use crate::tests::TestResult;
use crate::typetree::Node;
use std::collections::BTreeMap;
use std::path::PathBuf;

const EXPORT: &str = r#"{
  "build": "1",
  "scripts": { "Game.Thing": { "assembly": "Assembly-CSharp", "kind": "MonoBehaviour", "bases": ["Game.Base"], "fields": [
    { "name": "rarity", "kind": "enum", "type": "Game.Rarity", "tree": "UInt8", "decl": "Game.Base" },
    { "name": "label", "kind": "prim", "type": "System.String", "tree": "string" },
    { "name": "ranges", "kind": "struct", "type": "Game.Range", "tree": "Range", "seq": "list" },
    { "name": "icon", "kind": "pptr", "type": "UnityEngine.Sprite", "tree": "PPtr<Sprite>" } ] } },
  "types": { "Game.Range": [
    { "name": "min", "kind": "prim", "type": "System.Single", "tree": "float" },
    { "name": "count", "kind": "prim", "type": "System.Int32", "tree": "int" } ] },
  "enums": { "Game.Rarity": { "underlying": "System.Byte", "flags": false, "values": { "Common": 5, "None": 0 } } }
}"#;

fn node(level: u8, type_name: &str, name: &str) -> Node {
    Node {
        type_name: type_name.to_string(),
        name: name.to_string(),
        level,
        byte_size: 0,
        meta_flag: 0,
    }
}

fn tree(count_type: &str) -> Vec<Node> {
    vec![
        node(0, "MonoBehaviour", "Base"),
        node(1, "PPtr<GameObject>", "m_GameObject"),
        node(2, "int", "m_FileID"),
        node(2, "SInt64", "m_PathID"),
        node(1, "UInt8", "m_Enabled"),
        node(1, "PPtr<MonoScript>", "m_Script"),
        node(2, "int", "m_FileID"),
        node(2, "SInt64", "m_PathID"),
        node(1, "string", "m_Name"),
        node(2, "Array", "Array"),
        node(3, "int", "size"),
        node(3, "char", "data"),
        node(1, "UInt8", "rarity"),
        node(1, "string", "label"),
        node(2, "Array", "Array"),
        node(3, "int", "size"),
        node(3, "char", "data"),
        node(1, "vector", "ranges"),
        node(2, "Array", "Array"),
        node(3, "int", "size"),
        node(3, "Range", "data"),
        node(4, "float", "min"),
        node(4, count_type, "count"),
        node(1, "PPtr<Sprite>", "icon"),
        node(2, "int", "m_FileID"),
        node(2, "SInt64", "m_PathID"),
    ]
}

#[test]
fn export_parses_with_enums_and_declaring_classes() -> TestResult {
    let l = Layouts::parse(EXPORT)?;
    let thing = l.script("Game.Thing").ok_or("no script")?;
    assert_eq!(thing.bases, ["Game.Base"]);
    assert_eq!(thing.fields[0].decl.as_deref(), Some("Game.Base"));
    assert_eq!(thing.fields[2].kind, Kind::Struct);
    assert!(thing.fields[2].seq && !thing.fields[1].seq);
    let rarity = l.enum_def(&thing.fields[0].ty).ok_or("no enum")?;
    assert_eq!(rarity.underlying, "System.Byte");
    assert!(rarity.values.contains(&("Common".to_string(), 5)));
    Ok(())
}

#[test]
fn tree_fields_drop_the_header_and_fold_arrays() {
    let nodes = tree("int");
    let fields = own_fields(&nodes);
    let names: Vec<&str> = fields.iter().map(|f| f.name).collect();
    assert_eq!(names, ["rarity", "label", "ranges", "icon"]);
    assert!(fields[1].children.is_empty() && !fields[1].seq);
    assert!(fields[2].seq);
    assert_eq!(fields[2].type_name, "Range");
    assert_eq!(fields[2].children.len(), 2);
}

#[test]
fn mismatch_names_the_first_differing_field() -> TestResult {
    let l = Layouts::parse(EXPORT)?;
    let fields = &l.script("Game.Thing").ok_or("no script")?.fields;
    assert_eq!(mismatch(&l, fields, &own_fields(&tree("SInt32"))), None);
    let wrong = tree("float");
    let m = mismatch(&l, fields, &own_fields(&wrong)).ok_or("matched")?;
    assert_eq!(m, "ranges.count: int vs tree float");
    let m = mismatch(&l, &fields[..3], &own_fields(&wrong[..17])).ok_or("matched")?;
    assert_eq!(m, "ranges: not in the tree");
    Ok(())
}

/// `RSF_LAYOUTS`, else the highest build under `<repo>/out/layouts/`.
fn layouts_path() -> Option<PathBuf> {
    if let Some(p) = std::env::var_os("RSF_LAYOUTS") {
        return Some(PathBuf::from(p));
    }
    let root = PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/../../out/layouts"));
    let mut files: Vec<PathBuf> = std::fs::read_dir(root)
        .ok()?
        .filter_map(|e| Some(e.ok()?.path().join("layouts.json")))
        .filter(|p| p.is_file())
        .collect();
    files.sort();
    files.pop()
}

/// The fields both sides name, each side's order kept: what stays comparable when the export's
/// server build and the installed client differ (a field added to BaseEntity shifts every entity).
fn shared<'n>(fields: &[Field], tree: Vec<TreeField<'n>>) -> (Vec<Field>, Vec<TreeField<'n>>) {
    let kept: Vec<Field> = fields
        .iter()
        .filter(|f| tree.iter().any(|t| t.name == f.name))
        .cloned()
        .collect();
    let tree = tree
        .into_iter()
        .filter(|t| fields.iter().any(|f| f.name == t.name))
        .collect();
    (kept, tree)
}

/// Share of the install's script types the export reproduces on their shared fields.
const MIN_MATCH_PERCENT: usize = 95;

#[test]
#[ignore = "needs the Rust client install"]
fn export_matches_the_install_type_trees() -> TestResult {
    let Some(dir) = install::client_bundles() else {
        eprintln!("skipped: no client install");
        return Ok(());
    };
    let Some(path) = layouts_path() else {
        eprintln!("skipped: no out/layouts/<build>/layouts.json (rsre layouts)");
        return Ok(());
    };
    let layouts = Layouts::load(&path)?;
    let lib = Library::open_dir(&dir)?;
    let res = Resolver::new(&lib);
    let trees = script_trees(&res);

    let (mut exact, mut matched, mut unknown) = (0usize, 0usize, Vec::new());
    let mut differing = BTreeMap::new();
    for (name, info) in &trees {
        let Some(script) = layouts.script(name) else {
            unknown.push(name.as_str());
            continue;
        };
        let tree = own_fields(&info.nodes);
        exact += usize::from(mismatch(&layouts, &script.fields, &tree).is_none());
        let (fields, tree) = shared(&script.fields, tree);
        match mismatch(&layouts, &fields, &tree) {
            None => matched += 1,
            Some(m) => _ = differing.insert(name.as_str(), m),
        }
    }
    let compared = matched + differing.len();
    let pct = |n: usize| 100.0 * n as f64 / compared.max(1) as f64;
    eprintln!(
        "layouts {} vs client {:?}: of {compared} script types {exact} match exactly ({:.1}%), {matched} on shared fields ({:.1}%); {} not in the export",
        layouts.build,
        install::client_build(),
        pct(exact),
        pct(matched),
        unknown.len()
    );
    let limit = std::env::var("RSF_LAYOUT_LIST").map_or(20, |n| n.parse().unwrap_or(20));
    for (name, m) in differing.iter().take(limit) {
        eprintln!("  {name}: {m}");
    }
    unknown.sort_unstable();
    eprintln!("  not in the export: {:?}", &unknown[..unknown.len().min(limit)]);
    assert!(compared > 0, "no script type in the install is in {}", path.display());
    assert!(matched * 100 >= compared * MIN_MATCH_PERCENT);
    Ok(())
}
