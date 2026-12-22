//! A `this` the call gave its net id (`InitLoad`): pre holds an id-less node, which the tap marks destroyed as it has no
//! `net`; post the same one with an id. [`name`] turns the id into a field of the id-less node, so it is compared.

use serde_json::Value;

use crate::format::Vector;

/// The field [`name`] writes: null in pre, the id in post.
pub const NET_ID: &str = "net.ID";

pub fn name(v: &mut Vector) {
    let Some(this) = v.pre.nodes.first_mut().filter(|n| n.id.is_none() && n.destroyed && n.at.is_none()) else { return };
    let known: Vec<u64> = v.post.nodes.iter().filter_map(|n| n.id).collect();
    let [id] = known[..] else { return };
    if v.ent.is_some() || v.post.nodes.len() != 1 || v.post.nodes[0].ty != this.ty || v.post.nodes[0].destroyed {
        return;
    }
    this.destroyed = false;
    this.v.insert(NET_ID.to_owned(), Value::Null);
    let post = &mut v.post.nodes[0];
    post.id = None;
    post.save = None;
    post.v.insert(NET_ID.to_owned(), Value::from(id));
}

#[cfg(test)]
mod tests {
    use super::*;

    const DIR: &str = "";

    fn parse(pre: &str, post: &str) -> Result<Vector, String> {
        let line = format!(r#"{{"fn":"A.B","ent":null,"args":{{}},"pre":{{"nodes":[{pre}],"s":{{}}}},"post":{{"nodes":[{post}],"s":{{}}}},"calls":[],"enc":3,"src":"t#1"}}"#);
        crate::format::parse(&line, std::path::Path::new(DIR))
    }

    #[test]
    fn the_new_id_is_a_field() -> Result<(), String> {
        let v = parse(r#"{"id":null,"type":"Door","v":{"a":0},"destroyed":true}"#, r#"{"id":7,"type":"Door","v":{"a":0}}"#)?;
        assert_eq!(v.pre.nodes[0].v[NET_ID], Value::Null);
        assert_eq!((v.post.nodes[0].id, &v.post.nodes[0].v[NET_ID]), (None, &Value::from(7)));
        Ok(())
    }

    #[test]
    fn a_killed_this_stays_as_recorded() -> Result<(), String> {
        let v = parse(r#"{"id":null,"type":"Door","v":{},"destroyed":true}"#, r#"{"id":null,"type":"Door","v":{},"destroyed":true}"#)?;
        assert!(v.pre.nodes[0].destroyed && !v.pre.nodes[0].v.contains_key(NET_ID));
        Ok(())
    }
}
