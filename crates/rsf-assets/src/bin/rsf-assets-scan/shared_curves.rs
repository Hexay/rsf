//! `WorldSplineSharedData.dataList`, which no bundle holds: it is in `resources.assets`, without a type tree, so its
//! fields are read in the order the class declares them.

use super::cargo_prefabs::hex;
use super::npc_zones::Res;
use rsf_assets::serialized::{self, CLASS_MONOBEHAVIOUR};
use rsf_assets::typed::Cursor;
use serde_json::{Value as Json, json};
use std::path::Path;

const NAME: &str = "WorldSpline Prefab Shared Data";

fn points(c: &mut Cursor<'_>) -> Res<Vec<[String; 3]>> {
    (0..c.count(12)?).map(|_| Ok(c.floats::<3>()?.map(hex))).collect()
}

/// A `WorldSplineData` as truth trains.json's `datas` hold it; `lut`: each point's distance, x, y, z, in order.
fn curve(c: &mut Cursor<'_>) -> Res<Json> {
    let (at, tangents) = (points(c)?, points(c)?);
    let _lut_interval = c.f32()?;
    let entries = c.count(4)?;
    let mut lut = Vec::new();
    for _ in 0..entries {
        for _ in 0..c.count(16)? {
            lut.extend(c.floats::<4>()?.map(hex));
        }
    }
    let length = c.f32()?;
    let last = usize::try_from(c.i32()?)?;
    let end = |l: &[[String; 3]], i: usize| l.get(i).cloned().ok_or("a curve without its end");
    Ok(json!({
        "length": hex(length),
        "start": end(&at, 0)?,
        "end": end(&at, last)?,
        "startTangent": end(&tangents, 0)?,
        "endTangent": end(&tangents, last)?,
        "lutEntries": entries,
        "lut": lut,
    }))
}

/// `m_GameObject`, `m_Enabled`, `m_Script`, then `m_Name`.
fn name<'a>(c: &mut Cursor<'a>) -> Res<std::borrow::Cow<'a, str>> {
    c.pptr()?;
    c.bool()?;
    c.align()?;
    c.pptr()?;
    Ok(c.string()?)
}

/// The curves by `dataIndex`, from the install whose bundles are in `bundles`.
pub fn read(bundles: &Path) -> Res<Vec<Json>> {
    let install = bundles.parent().ok_or("the bundles' directory has no parent")?;
    let path = ["RustDedicated_Data", "RustClient_Data"].map(|d| install.join(d).join("resources.assets"));
    let path = path.iter().find(|p| p.exists()).ok_or_else(|| format!("no resources.assets in {}", install.display()))?;
    let data = std::fs::read(path)?;
    let file = serialized::read(&data)?;
    for o in file.objects.iter().filter(|o| o.class_id == CLASS_MONOBEHAVIOUR) {
        let mut c = Cursor::new(&data, o.start, o.start + o.size as usize)?;
        if !name(&mut c).is_ok_and(|n| n == NAME) {
            continue;
        }
        let curves = (0..c.count(4)?).map(|_| curve(&mut c)).collect::<Res<_>>()?;
        c.finish()?;
        return Ok(curves);
    }
    Err(format!("{}: no {NAME:?}", path.display()).into())
}
