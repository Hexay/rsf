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
use super::series::{MAX, Mode, Target, render};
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

/// firstdiv's watch stream on a window pair (vanilla dir with `watch.jsonl` only): frames are ours'.
#[test]
fn firstdiv_reads_a_window_watch_pair() -> R {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..").canonicalize().map_err(|e| e.to_string())?;
    // Gotcha: the schema and allow-list defaults are cwd-relative.
    std::env::set_current_dir(&root).map_err(|e| e.to_string())?;
    let dir = std::env::temp_dir().join(format!("firstdiv-watch-{}", std::process::id()));
    let (a, b) = (dir.join("vanilla"), dir.join("ours"));
    for (d, s) in [(&a, stream(100, |k| if k >= 2 { 25.7265 } else { 25.0 }, 104, false)?), (&b, stream(1, |_| 25.0, 104, false)?)] {
        std::fs::create_dir_all(d).map_err(|e| e.to_string())?;
        std::fs::write(d.join("watch.jsonl"), s).map_err(|e| e.to_string())?;
    }
    assert_eq!(crate::firstdiv::mode_of(&a), crate::firstdiv::Mode::Window);
    let hits = super::firsts(&a.join("watch.jsonl"), &b.join("watch.jsonl"), &By::Time(0.05), false);
    _ = std::fs::remove_dir_all(&dir);
    let hits = hits?;
    assert_eq!(hits.len(), 1, "statics equal");
    assert_eq!((hits[0].0.ours_f, hits[0].0.path.as_str()), (3, "baseEntity.pos.y"));
    Ok(())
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
    assert_eq!((r.statics[0].first.vanilla_f, r.statics[0].frames), (100, 5));
    let t = Target::Static("@SpawnHandler.Instance.SpawnGroups.Count".into());
    let all = render(&t, &Mode::All, MAX, &ids, &van, &ours, &pairs);
    assert!(all.starts_with("-- static @SpawnHandler.Instance.SpawnGroups.Count: 5 of 5 paired frames differ, first f100 last f104"), "{all}");
    assert_eq!(all.lines().count(), 6);
    let t = Target::Ent { vid: 12668, oid: 12668, path: "baseEntity.pos.y".into() };
    let diff = render(&t, &Mode::Diff, 2, &ids, &van, &ours, &pairs);
    assert_eq!(diff.lines().filter(|l| l.starts_with('!')).count(), 2, "{diff}");
    assert!(diff.contains("1 more (--max)"), "{diff}");
    Ok(())
}

#[test]
fn by_vt_pairs_ours_on_vanillas_clock_and_skips_held_frames() -> R {
    let b = |t: f32| format!("0x{:08x}", t.to_bits());
    let rec = |f: i64, tt: f32, vt: Option<f32>| {
        let mut r = json!({"f": f, "tt": b(tt), "statics": {"X.Y": 1}});
        if let Some(v) = vt {
            r["vt"] = b(v).into();
        }
        format!("{r}\n")
    };
    let van = load::read((rec(1, 100.0, None) + &rec(2, 100.1, None)).as_bytes(), &schema()?)?;
    // ours runs 0.07 s ahead; its first frame is held (no vt)
    let ours = load::read((rec(5, 0.0, None) + &rec(6, 100.07, Some(100.0)) + &rec(7, 100.17, Some(100.1))).as_bytes(), &schema()?)?;
    assert_eq!(pair(&van, &ours, &By::Vt(0.05)), [(0, 1), (1, 2)]);
    assert_eq!(pair(&van, &ours, &By::Time(0.05)), [(1, 1)], "on ours' tt the 70 ms lead shifts a frame");
    let old = load::read(rec(6, 100.0, None).as_bytes(), &schema()?)?;
    assert_eq!(pair(&van, &old, &By::Vt(0.05)), [(0, 0)], "no vt anywhere: by tt");
    Ok(())
}
