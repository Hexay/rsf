use super::{Value, children_table, walk};
use crate::serialized::RefType;
use crate::typetree::{Node, TypeInfo};
use std::io;

fn node(level: u8, type_name: &str, name: &str) -> Node {
    let (type_name, name) = (type_name.to_owned(), name.to_owned());
    Node { type_name, name, level, byte_size: 0, meta_flag: 0 }
}

#[test]
fn children_follow_levels() {
    let nodes: Vec<Node> = [0, 1, 2, 2, 1, 2, 3, 1].into_iter().map(|l| node(l, "", "")).collect();
    let k = children_table(&nodes);
    assert_eq!(k[0], vec![1, 4, 7]);
    assert_eq!(k[1], vec![2, 3]);
    assert_eq!(k[4], vec![5]);
    assert_eq!(k[5], vec![6]);
    assert!(k[7].is_empty());
}

fn ref_type(class: &str, field: (&str, &str)) -> RefType {
    let nodes = vec![node(0, class, "Base"), node(1, field.0, field.1)];
    let info = TypeInfo { class_id: -1, script_type_index: -1, nodes, hash: 0 };
    RefType { info, class_name: class.into(), namespace: String::new(), assembly: "Asm".into() }
}

fn string(out: &mut Vec<u8>, s: &str) {
    out.extend(i32::try_from(s.len()).unwrap_or(i32::MAX).to_le_bytes());
    out.extend(s.as_bytes());
    out.resize(out.len().next_multiple_of(4), 0);
}

/// Two entries whose data differ in layout, a null one, then a field after the registry.
fn registry(refs: &[RefType]) -> io::Result<(Vec<Option<String>>, Option<i64>)> {
    let nodes = [
        node(0, "MonoBehaviour", "Base"),
        node(1, "vector", "RefIds"),
        node(2, "Array", "Array"),
        node(3, "int", "size"),
        node(3, "ReferencedObject", "data"),
        node(4, "SInt64", "rid"),
        node(4, "ReferencedManagedType", "type"),
        node(5, "string", "class"),
        node(5, "string", "ns"),
        node(5, "string", "asm"),
        node(4, "ReferencedObjectData", "data"),
        node(1, "int", "after"),
    ];
    let mut data = 3i32.to_le_bytes().to_vec();
    for (rid, class) in [(1i64, "A"), (2, "B"), (-2, "")] {
        data.extend(rid.to_le_bytes());
        string(&mut data, class);
        string(&mut data, "");
        string(&mut data, if class.is_empty() { "" } else { "Asm" });
        match class {
            "A" => string(&mut data, "first"),
            "B" => data.extend(7i32.to_le_bytes()),
            _ => {}
        }
    }
    data.extend(9i32.to_le_bytes());
    let size = u32::try_from(data.len()).map_err(io::Error::other)?;
    let v = walk(&data, (&nodes, refs), 0, size, &[])?;
    let skipped = walk(&data, (&nodes, refs), 0, size, &["RefIds"])?;
    let after = v.get("after").and_then(Value::as_i64);
    assert_eq!(skipped.get("after").and_then(Value::as_i64), after);
    let entries = v.get("RefIds").and_then(Value::as_array).unwrap_or_default();
    let field = |e: &Value<'_>| match (e.path("data.text"), e.path("data.number")) {
        (Some(Value::Str(s)), None) => Some(s.clone()),
        (None, Some(Value::Int(i))) => Some(i.to_string()),
        _ => None,
    };
    Ok((entries.iter().map(field).collect(), after))
}

#[test]
fn referenced_data_is_read_through_its_own_type() -> io::Result<()> {
    let refs = [ref_type("B", ("int", "number")), ref_type("A", ("string", "text"))];
    let (entries, after) = registry(&refs)?;
    assert_eq!(entries, [Some("first".to_owned()), Some("7".to_owned()), None]);
    assert_eq!(after, Some(9));
    Ok(())
}

#[test]
fn a_referenced_type_without_a_tree_is_an_error() {
    assert!(registry(&[ref_type("A", ("string", "text"))]).is_err_and(|e| e.to_string().contains('B')));
}
