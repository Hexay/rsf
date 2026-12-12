//! A script's fields as its type tree describes them.

use crate::behaviour;
use crate::resolve::Resolver;
use crate::typetree::{Node, TypeInfo};
use std::collections::HashMap;

/// One field of a type tree. For an array, `type_name` and `children` are the element's.
#[derive(Debug)]
pub struct TreeField<'n> {
    pub name: &'n str,
    pub type_name: &'n str,
    pub seq: bool,
    pub children: Vec<TreeField<'n>>,
}

const HEADER: [&str; 4] = ["m_GameObject", "m_Enabled", "m_Script", "m_Name"];

/// A MonoBehaviour tree's fields after the engine's own header: the script's serialized fields.
pub fn own_fields(nodes: &[Node]) -> Vec<TreeField<'_>> {
    let mut at = 1;
    let mut out = Vec::new();
    while at < nodes.len() {
        out.push(subtree(nodes, &mut at));
    }
    let header = out
        .iter()
        .zip(HEADER)
        .take_while(|(f, h)| f.name == *h)
        .count();
    out.drain(..header);
    out
}

fn subtree<'n>(nodes: &'n [Node], at: &mut usize) -> TreeField<'n> {
    let n = &nodes[*at];
    *at += 1;
    let mut children = Vec::new();
    while *at < nodes.len() && nodes[*at].level > n.level {
        children.push(subtree(nodes, at));
    }
    let mut seq = false;
    let mut type_name = n.type_name.as_str();
    if type_name == "string" {
        children.clear();
    } else if let [array] = children.as_mut_slice()
        && array.type_name == "Array"
        && array.children.len() == 2
        && let Some(data) = array.children.pop()
    {
        (seq, type_name, children) = (true, data.type_name, data.children);
    }
    TreeField {
        name: &n.name,
        type_name,
        seq,
        children,
    }
}

/// Every script with a MonoBehaviour type somewhere in the library, by `Namespace.Class`, with
/// that type (first one found). Parses every section: seconds to minutes on a whole client.
pub fn script_trees<'r, B: AsRef<[u8]>>(res: &'r Resolver<'_, B>) -> HashMap<String, &'r TypeInfo> {
    let mut out = HashMap::new();
    for id in res.ids() {
        for (name, info) in behaviour::script_types(res, id).unwrap_or_default() {
            out.entry(name).or_insert(info);
        }
    }
    out
}
