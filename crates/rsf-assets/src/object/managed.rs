//! `[SerializeReference]` objects: an entry of `references.RefIds` names its managed type, and its `data` is
//! laid out by that type's own tree (`SerializedFile::ref_types`), not by the object's.

use super::{Value, Walker, children_table};
use crate::reader::{Reader, bad};
use crate::serialized::RefType;
use std::collections::BTreeMap;
use std::io;

/// The type name of a `RefIds` entry: `rid`, `type`, `data`.
pub(super) const ENTRY: &str = "ReferencedObject";
const DATA: &str = "ReferencedObjectData";

fn tree_of<'t>(refs: &'t [RefType], ty: Option<&Value<'_>>) -> io::Result<Option<&'t RefType>> {
    let part = |k: &str| ty.and_then(|t| t.get(k)).and_then(Value::as_str).unwrap_or_default();
    let (class, ns, asm) = (part("class"), part("ns"), part("asm"));
    if class.is_empty() {
        return Ok(None); // a null reference
    }
    let found = refs.iter().find(|t| t.class_name == class && t.namespace == ns && t.assembly == asm);
    found.map(Some).ok_or_else(|| bad(format!("no type tree for the referenced {asm} {ns}.{class}")))
}

impl Walker<'_, '_> {
    /// The entry at node `at`, its `data` read through the named type's tree.
    pub(super) fn read_referenced<'a>(&self, r: &mut Reader<'a>, at: usize) -> io::Result<Value<'a>> {
        let mut out = BTreeMap::new();
        for &k in &self.kids[at] {
            let node = &self.nodes[k];
            let value = if node.type_name != DATA {
                self.read_node(r, k)?
            } else if let Some(t) = tree_of(self.refs, out.get("type"))? {
                let nodes = &t.info.nodes;
                Walker { nodes, kids: children_table(nodes), prune: self.prune, refs: self.refs }.read_node(r, 0)?
            } else {
                Value::Map(BTreeMap::new())
            };
            out.insert(node.name.clone(), value);
        }
        Ok(Value::Map(out))
    }
}
