//! Reads an object's bytes into a [`Value`] tree, driven by its type tree. Alignment is
//! relative to the serialized file start, so `data` must be the whole file.

pub mod json;
mod value;

pub use value::{AssetRef, Value};

use crate::reader::{Reader, bad};
use crate::serialized::{Object, SerializedFile};
use crate::typetree::Node;
use std::collections::BTreeMap;
use std::io;

/// Reads `o` out of `data`, the serialized file `sf` was parsed from.
pub fn read<'a>(data: &'a [u8], sf: &SerializedFile, o: &Object) -> io::Result<Value<'a>> {
    read_with(data, sf.nodes(o), o.start, o.size)
}

/// Like [`read`], but fields named in `prune` (at any depth) are stepped over without building
/// values, and are missing from their parent map. Shaders use it to skip their GPU programs.
pub fn read_pruned<'a>(
    data: &'a [u8],
    sf: &SerializedFile,
    o: &Object,
    prune: &[&str],
) -> io::Result<Value<'a>> {
    walk(data, sf.nodes(o), o.start, o.size, prune)
}

pub fn read_with<'a>(
    data: &'a [u8],
    nodes: &[Node],
    start: usize,
    size: u32,
) -> io::Result<Value<'a>> {
    walk(data, nodes, start, size, &[])
}

fn walk<'a>(
    data: &'a [u8],
    nodes: &[Node],
    start: usize,
    size: u32,
    prune: &[&str],
) -> io::Result<Value<'a>> {
    if nodes.is_empty() {
        return Err(bad("object has no type tree"));
    }
    let w = Walker {
        nodes,
        kids: children_table(nodes),
        prune,
    };
    let mut r = Reader::window(data, start, start + size as usize)?;
    w.read_node(&mut r, 0)
}

/// Direct children of every node, computed once per object.
fn children_table(nodes: &[Node]) -> Vec<Vec<usize>> {
    let mut kids = vec![Vec::new(); nodes.len()];
    let mut stack: Vec<usize> = Vec::new();
    for (i, n) in nodes.iter().enumerate() {
        while stack.last().is_some_and(|&p| nodes[p].level >= n.level) {
            stack.pop();
        }
        if let Some(&p) = stack.last() {
            kids[p].push(i);
        }
        stack.push(i);
    }
    kids
}

fn length(r: &mut Reader<'_>, max: i32, what: &str) -> io::Result<usize> {
    let len = r.i32_le()?;
    if !(0..=max).contains(&len) {
        return Err(bad(format!("implausible {what} length {len}")));
    }
    Ok(len as usize)
}

/// Fixed byte width of a scalar type name, if it is one.
fn scalar_size(type_name: &str) -> Option<usize> {
    Some(match type_name {
        "SInt8" | "UInt8" | "char" | "bool" => 1,
        "SInt16" | "short" | "UInt16" | "unsigned short" => 2,
        "SInt32" | "int" | "Type*" | "UInt32" | "unsigned int" | "float" => 4,
        "SInt64" | "long long" | "FileSize" | "UInt64" | "unsigned long long" | "double" => 8,
        _ => return None,
    })
}

struct Walker<'n, 'p> {
    nodes: &'n [Node],
    kids: Vec<Vec<usize>>,
    prune: &'p [&'p str],
}

impl Walker<'_, '_> {
    fn is_array(&self, at: usize) -> bool {
        self.kids[at]
            .first()
            .is_some_and(|&k| self.nodes[k].type_name == "Array")
    }

    fn read_node<'a>(&self, r: &mut Reader<'a>, at: usize) -> io::Result<Value<'a>> {
        let node = &self.nodes[at];
        let kids = &self.kids[at];
        let value = match node.type_name.as_str() {
            "SInt8" => Value::Int(r.u8()? as i8 as i64),
            "UInt8" | "char" => Value::Int(r.u8()? as i64),
            "bool" => Value::Bool(r.u8()? != 0),
            "SInt16" | "short" => Value::Int(r.i16_le()? as i64),
            "UInt16" | "unsigned short" => Value::Int(r.u16_le()? as i64),
            "SInt32" | "int" | "Type*" => Value::Int(r.i32_le()? as i64),
            "UInt32" | "unsigned int" => Value::Int(r.u32_le()? as i64),
            "SInt64" | "long long" | "FileSize" => Value::Int(r.i64_le()?),
            "UInt64" | "unsigned long long" => Value::Int(r.u64_le()? as i64),
            "float" => Value::Float(r.f32_le()? as f64),
            "double" => Value::Float(r.f64_le()?),
            "string" => {
                let len = length(r, 1 << 24, "string")?;
                let b = r.take(len)?;
                r.align(4)?;
                Value::Str(String::from_utf8_lossy(b).into_owned())
            }
            "TypelessData" => {
                let len = length(r, 1 << 30, "byte array")?;
                Value::Bytes(r.take(len)?)
            }
            "map" => {
                let first = *kids
                    .first()
                    .ok_or_else(|| bad("map without an array child"))?;
                let mut out = BTreeMap::new();
                for entry in self.read_array(r, first)? {
                    let key = match entry.get("first") {
                        Some(Value::Str(s)) => s.clone(),
                        Some(Value::Int(i)) => i.to_string(),
                        _ => continue,
                    };
                    if let Some(v) = entry.get("second") {
                        out.insert(key, v.clone());
                    }
                }
                Value::Map(out)
            }
            _ if self.is_array(at) => self.read_array_or_bytes(r, kids[0])?,
            _ if node.type_name.starts_with("PPtr<") => Value::Pptr(r.i32_le()?, r.i64_le()?),
            _ => {
                let mut out = BTreeMap::new();
                for &k in kids {
                    if self.prune.contains(&self.nodes[k].name.as_str()) {
                        self.skip_node(r, k)?;
                    } else {
                        out.insert(self.nodes[k].name.clone(), self.read_node(r, k)?);
                    }
                }
                Value::Map(out)
            }
        };
        if node.aligns() {
            r.align(4)?;
        }
        Ok(value)
    }

    /// One-byte element arrays (index buffers, vertex blobs) stay as a borrowed byte run.
    fn read_array_or_bytes<'a>(&self, r: &mut Reader<'a>, array: usize) -> io::Result<Value<'a>> {
        let kids = &self.kids[array];
        let byte_element = kids.get(1).is_some_and(|&k| {
            matches!(self.nodes[k].type_name.as_str(), "UInt8" | "SInt8" | "char")
        });
        if !byte_element {
            return Ok(Value::Array(self.read_array(r, array)?));
        }
        let len = length(r, 1 << 30, "byte array")?;
        let bytes = r.take(len)?;
        // The element's align flag applies once after the run, not per element.
        if self.nodes[array].aligns() || self.nodes[kids[1]].aligns() {
            r.align(4)?;
        }
        Ok(Value::Bytes(bytes))
    }

    /// An Array node has two children: the size, then the element template.
    fn read_array<'a>(&self, r: &mut Reader<'a>, array: usize) -> io::Result<Vec<Value<'a>>> {
        let kids = &self.kids[array];
        if kids.len() < 2 {
            return Err(bad("array node is missing its size or element type"));
        }
        let count = length(r, 1 << 26, "array")?;
        let mut out = Vec::with_capacity(count.min(1024));
        for _ in 0..count {
            out.push(self.read_node(r, kids[1])?);
        }
        if self.nodes[array].aligns() {
            r.align(4)?;
        }
        Ok(out)
    }

    /// Advances past a node exactly as `read_node` would, building nothing.
    fn skip_node(&self, r: &mut Reader<'_>, at: usize) -> io::Result<()> {
        let node = &self.nodes[at];
        let kids = &self.kids[at];
        if let Some(n) = scalar_size(&node.type_name) {
            r.skip(n)?;
        } else if node.type_name == "string" {
            let len = length(r, 1 << 24, "string")?;
            r.skip(len)?;
            r.align(4)?;
        } else if node.type_name == "TypelessData" {
            let len = length(r, 1 << 30, "byte array")?;
            r.skip(len)?;
        } else if node.type_name == "map" || self.is_array(at) {
            let array = *kids
                .first()
                .ok_or_else(|| bad("map without an array child"))?;
            self.skip_array(r, array)?;
        } else if node.type_name.starts_with("PPtr<") {
            r.skip(12)?;
        } else {
            for &k in kids {
                self.skip_node(r, k)?;
            }
        }
        if node.aligns() {
            r.align(4)?;
        }
        Ok(())
    }

    fn skip_array(&self, r: &mut Reader<'_>, array: usize) -> io::Result<()> {
        let kids = &self.kids[array];
        if kids.len() < 2 {
            return Err(bad("array node is missing its size or element type"));
        }
        let element = kids[1];
        let count = length(r, 1 << 30, "array")?;
        let el = &self.nodes[element];
        let byte_run = matches!(el.type_name.as_str(), "UInt8" | "SInt8" | "char");
        match scalar_size(&el.type_name) {
            // Matches read_array_or_bytes: one align after a byte run.
            _ if byte_run => {
                r.skip(count)?;
                if el.aligns() {
                    r.align(4)?;
                }
            }
            Some(n) if !el.aligns() => r.skip(count * n)?,
            _ => {
                for _ in 0..count {
                    self.skip_node(r, element)?;
                }
            }
        }
        if self.nodes[array].aligns() {
            r.align(4)?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::children_table;
    use crate::typetree::Node;

    fn node(level: u8) -> Node {
        Node {
            type_name: String::new(),
            name: String::new(),
            level,
            byte_size: 0,
            meta_flag: 0,
        }
    }

    #[test]
    fn children_follow_levels() {
        let nodes: Vec<Node> = [0, 1, 2, 2, 1, 2, 3, 1].into_iter().map(node).collect();
        let k = children_table(&nodes);
        assert_eq!(k[0], vec![1, 4, 7]);
        assert_eq!(k[1], vec![2, 3]);
        assert_eq!(k[4], vec![5]);
        assert_eq!(k[5], vec![6]);
        assert!(k[7].is_empty());
    }
}
