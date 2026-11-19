use serde_json::json;

use super::{Filter, probes, range, show, watch};

fn filter(fields: &[&str], ents: &[u64]) -> Filter {
    Filter {
        ents: ents.to_vec(),
        fields: fields.iter().map(|s| (*s).to_owned()).collect(),
        t: (f64::NEG_INFINITY, f64::INFINITY),
        frames: (i64::MIN, i64::MAX),
        max: usize::MAX,
        bits: false,
    }
}

#[test]
fn hex_floats_decode_in_scalars_arrays_and_objects() {
    assert_eq!(show(&json!("0x3fc00000"), false), "1.5");
    assert_eq!(show(&json!("0x3ff8000000000000"), false), "1.5");
    assert_eq!(show(&json!(["0x3f800000", "0x00000000"]), false), "[1.0, 0.0]");
    assert_eq!(show(&json!({ "a": "0xbf800000" }), true), "{a: -1.0(0xbf800000)}");
    assert_eq!(show(&json!("rock"), false), "\"rock\"");
    assert_eq!(show(&json!(42), false), "42");
}

#[test]
fn probe_lines_keep_head_and_filtered_fields() {
    let r = json!({"t": 1800000001.5, "seq": 3, "fn": "T.Hurt", "depth": 1, "ent": 41, "user": null, "pt": 2.25,
        "v": {"target": 41, "amount": "0x40000000", "ret": 42}, "stack": ["T.Mid", "T.Top"]});
    let all = probes::line_of(7, &r, &filter(&[], &[]));
    assert_eq!(all, "L7 t=1800000001.5 seq=3 T.Hurt ent=41 pt=2.25 d=1 amount=2.0 ret=42 target=41 stack=[T.Mid < T.Top]");
    let some = probes::line_of(7, &r, &filter(&["amount"], &[]));
    assert!(some.contains("amount=2.0") && !some.contains("target="), "{some}");
}

#[test]
fn watch_statics_and_fields_filter_without_a_schema() -> Result<(), String> {
    let st = json!({"f": 5, "tt": "0x3f800000", "statics": {"TOD_Sky.Instance.Cycle.Hour": "0x41400000", "Other.X": 1}});
    let got = watch::record(&st, &filter(&[], &[]), &["Cycle.Hour".into()], false, None)?;
    assert_eq!(got.as_deref(), Some(" statics TOD_Sky.Instance.Cycle.Hour=12.0"));
    let ent = json!({"f": 5, "tt": "0x3f800000", "ent": 9, "pid": 77, "save": "", "v": {"rsf.pinned": "puppet", "health": "0x42c80000"}});
    assert_eq!(watch::record(&ent, &filter(&["health"], &[9]), &[], false, None)?.as_deref(), Some(" ent=9 pid=77 @health=100.0"));
    assert_eq!(watch::record(&ent, &filter(&[], &[8]), &[], false, None)?, None, "other entity");
    assert_eq!(watch::record(&st, &filter(&[], &[9]), &[], false, None)?, None, "--ent hides statics");
    Ok(())
}

#[test]
fn ranges_take_open_ends() -> Result<(), String> {
    assert_eq!(range(Some("3-"), 0i64, 99)?, (3, 99));
    assert_eq!(range(Some("-4"), 0i64, 99)?, (0, 4));
    assert_eq!(range(Some("7"), 0i64, 99)?, (7, 7));
    assert_eq!(range(None, 0.0, 1.0)?, (0.0, 1.0));
    Ok(())
}
