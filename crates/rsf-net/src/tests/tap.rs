use crate::tap::{Mark, format_line, parse, parse_mark};

#[test]
fn reads_every_recipient_of_a_broadcast() -> Result<(), String> {
    let r = parse(r#"{"t":2,"conn":5,"dir":"out","type":"Effect","len":1,"to":3,"fake":true,"conns":[5,61, 7],"raw":"9f"}"#)?;
    assert_eq!((r.conns, r.raw), (vec![5, 61, 7], vec![0x9f]));
    Ok(())
}

#[test]
fn tells_markers_from_packets() {
    let m = |label: &str, t| Some(Mark { t, label: label.into() });
    assert_eq!(parse_mark(r#"{"t":1793200000.125,"kind":"mark","label":"s1:start"}"#), m("s1:start", 1793200000.125));
    assert_eq!(parse_mark(r#"{"t":3.5,"mark":"scenario-1:start"}"#), m("scenario-1:start", 3.5));
    assert_eq!(parse_mark(r#"{"t":4,"conn":0,"dir":"mark","type":"mark","label":"end"}"#), m("end", 4.0));
    assert_eq!(parse_mark(r#"{"t":1,"conn":1,"dir":"in","type":"Tick","len":1,"to":1,"raw":"a8"}"#), None);
    assert!(parse(r#"{"t":3.5,"mark":"x"}"#).is_err(), "a marker is no packet");
}

#[test]
fn parses_a_vanilla_tap_line() -> Result<(), String> {
    let r = parse(
        r#"{"t":1.5,"conn":18446744072328424364,"dir":"out","type":"GroupEnter","len":5,"to":1,"fake":true,"raw":"9f01000000"}"#,
    )?;
    assert_eq!(r.conn, 18446744072328424364);
    assert_eq!((r.dir.as_str(), r.ty.as_str()), ("out", "GroupEnter"));
    assert_eq!((r.t, r.to, r.fake), (1.5, 1, true));
    assert_eq!(r.raw, [0x9f, 1, 0, 0, 0]);
    Ok(())
}

#[test]
fn formats_what_the_tap_writes() -> Result<(), String> {
    let line = format_line(1.25, 7, "in", 1, &[0xa8, 0x01]).ok_or("skipped")?;
    assert_eq!(
        line,
        r#"{"t":1.250000,"conn":7,"dir":"in","type":"PackedSyncVar","len":2,"to":1,"raw":"a801"}"#
    );
    assert_eq!(parse(&line)?.raw, [0xa8, 0x01]);
    assert_eq!(
        format_line(0.0, 1, "out", 1, &[0x13]),
        None,
        "raknet ids are skipped"
    );
    Ok(())
}
