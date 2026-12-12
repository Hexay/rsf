//! Export vs type tree: names, order, array-ness and type names, through inline types.

use super::{Field, Kind, Layouts, TreeField};

/// Unity stops describing inline types this deep; past it the tree has no children to compare.
const MAX_DEPTH: usize = 8;

/// Spellings one tree type goes by.
fn canon(t: &str) -> &str {
    match t {
        "SInt32" => "int",
        "UInt32" => "unsigned int",
        "long long" => "SInt64",
        "unsigned long long" => "UInt64",
        "short" => "SInt16",
        "unsigned short" => "UInt16",
        "char" => "UInt8",
        other => other,
    }
}

/// The first difference between exported `fields` and a tree's, as `path: what`; `None` = match.
pub fn mismatch(layouts: &Layouts, fields: &[Field], tree: &[TreeField<'_>]) -> Option<String> {
    walk(layouts, fields, tree, 0)
}

fn walk(l: &Layouts, fields: &[Field], tree: &[TreeField<'_>], depth: usize) -> Option<String> {
    // the registry `[SerializeReference]` fields index: the serializer's, not a field
    let tree = match tree.split_last() {
        Some((last, rest)) if last.type_name == "ManagedReferencesRegistry" => rest,
        _ => tree,
    };
    for (i, f) in fields.iter().enumerate() {
        let Some(t) = tree.get(i) else {
            return Some(format!("{}: not in the tree", f.name));
        };
        if t.name != f.name {
            return Some(format!("{}: the tree has {} here", f.name, t.name));
        }
        if t.seq != f.seq {
            return Some(format!("{}: array-ness differs", f.name));
        }
        if canon(t.type_name) != canon(&f.tree) {
            return Some(format!("{}: {} vs tree {}", f.name, f.tree, t.type_name));
        }
        if f.kind == Kind::Struct
            && depth < MAX_DEPTH
            && let Some(inner) = l.nested(&f.ty)
            && let Some(m) = walk(l, inner, &t.children, depth + 1)
        {
            return Some(format!("{}.{m}", f.name));
        }
    }
    tree.get(fields.len())
        .map(|t| format!("{}: only in the tree", t.name))
}
