use std::path::Path;

use base64::Engine as _;
use rsf_proto::Message;
use rsf_proto::generated::global::NetworkableId;
use rsf_proto::generated::protobuf::{BaseEntity, BaseNetworkable, Entity};
use serde_json::json;

use super::super::allow::Allow;
use super::super::ids::IdMap;
use super::super::tree::Schema;
use super::report::{Ctx, report};
use super::{By, load, pair};

type R<T = ()> = Result<T, String>;

fn schema() -> R<Schema> {
    Schema::load(&Path::new(env!("CARGO_MANIFEST_DIR")).join("../..").join(super::DEFAULT_SCHEMA))
}

/// `frames` records of entity 12668 (prefab 7) from frame `f0`, y = `y(k)`, plus a statics record.
fn stream(f0: i64, y: impl Fn(i64) -> f32, groups: i64, field: bool) -> R<String> {
    let mut s = String::new();
    for k in 0..5 {
        let e = Entity {
            base_networkable: Some(Box::new(BaseNetworkable { uid: NetworkableId(12668), prefab_id: 7, ..Default::default() })),
            base_entity: Some(Box::new(BaseEntity { pos: rsf_proto::generated::unityengine::Vector3 { x: 1.0, y: y(k), z: 2.0 }, ..Default::default() })),
            ..Default::default()
        };
        let save = base64::engine::general_purpose::STANDARD.encode(e.to_bytes().map_err(|e| e.to_string())?);
        let tt = format!("0x{:08x}", (10.0 + 0.0333 * k as f32).to_bits());
        let mut r = json!({"f": f0 + k, "tt": tt, "ent": 12668, "pid": 7, "save": save});
        if field {
            r["v"] = json!({"FSMComponent.CurrentState.Name": "Roam"});
        }
        s.push_str(&format!("{r}\n{}\n", json!({"f": f0 + k, "tt": tt, "statics": {"SpawnHandler.Instance.SpawnGroups.Count": groups}})));
    }
    Ok(s)
}

#[test]
fn names_the_first_differing_frame_and_field() -> R {
    let s = schema()?;
    let van = load::read(stream(100, |k| if k >= 2 { 25.7265 } else { 25.0 }, 106, true)?.as_bytes(), &s)?;
    let ours = load::read(stream(1, |_| 25.0, 104, false)?.as_bytes(), &s)?;
    let pairs = pair(&van, &ours, &By::Time(0.05));
    assert_eq!(pairs, pair(&van, &ours, &By::Frame(-99)));
    assert_eq!(pairs.len(), 5);
    let ids = IdMap::identity(None);
    let allow = Allow::parse("")?;
    let name = |p: u32| format!("p{p}");
    let r = report(&Ctx { ids: &ids, allow: &allow, name: &name, skip: Vec::new() }, &van, &ours, &pairs);
    let first = r.first.as_ref().ok_or("no first")?;
    assert_eq!((first.vanilla_f, first.ours_f, first.path.as_str(), first.prefab.as_str()), (102, 3, "baseEntity.pos.y", "p7"));
    assert_eq!((r.fields.len(), r.fields[0].frames), (1, 3), "the vanilla-only field is not a difference");
    assert_eq!(r.statics.len(), 1);
    assert_eq!(r.statics[0].vanilla_f, 100);
    Ok(())
}
