//! Scene graph walks: a GameObject's Transform and a Transform's world pose through its fathers.

use crate::object::AssetRef;
use crate::reader::bad;
use crate::resolve::{Located, Resolver};
use crate::serialized::CLASS_TRANSFORM;
use crate::transform::{IDENTITY, multiply, point, trs};
use crate::typed::{GameObject, Transform};
use std::io;

/// World position and rotation (x, y, z, w) in Unity coordinates.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Pose {
    pub position: [f32; 3],
    pub rotation: [f32; 4],
}

fn qmul(a: [f32; 4], b: [f32; 4]) -> [f32; 4] {
    let [ax, ay, az, aw] = a;
    let [bx, by, bz, bw] = b;
    [
        aw * bx + ax * bw + ay * bz - az * by,
        aw * by - ax * bz + ay * bw + az * bx,
        aw * bz + ax * by - ay * bx + az * bw,
        aw * bw - ax * bx - ay * by - az * bz,
    ]
}

/// The Transform component of a GameObject (RectTransforms are not Transforms here).
pub fn transform_of<'r, B: AsRef<[u8]>>(
    res: &'r Resolver<'_, B>,
    go: Located<'_>,
) -> io::Result<Located<'r>> {
    let g: GameObject = res.typed(go).map_err(io::Error::other)?;
    for c in &g.components {
        if let Some(at) = res.resolve(go.section, *c)?
            && at.object.class_id == CLASS_TRANSFORM
        {
            return Ok(at);
        }
    }
    Err(bad(format!("GameObject {:?} has no Transform", g.name)))
}

/// World pose of a Transform: its local pose composed with every father's.
pub fn world_pose<B: AsRef<[u8]>>(res: &Resolver<'_, B>, at: Located<'_>) -> io::Result<Pose> {
    let mut m = IDENTITY;
    let mut rotation = [0.0, 0.0, 0.0, 1.0];
    let mut next = Some(at);
    while let Some(here) = next {
        let t: Transform = res.typed(here).map_err(io::Error::other)?;
        m = multiply(&trs(t.local_position, t.local_rotation, t.local_scale), &m);
        rotation = qmul(t.local_rotation, rotation);
        next = father(res, here, t.father)?;
    }
    Ok(Pose {
        position: point(&m, [0.0; 3]),
        rotation,
    })
}

fn father<'r, B: AsRef<[u8]>>(
    res: &'r Resolver<'_, B>,
    from: Located<'_>,
    r: AssetRef,
) -> io::Result<Option<Located<'r>>> {
    if r.is_null() {
        return Ok(None);
    }
    res.resolve(from.section, r)?
        .map(Some)
        .ok_or_else(|| bad("unresolved Transform father"))
}
