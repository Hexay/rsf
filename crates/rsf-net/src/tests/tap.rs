use crate::tap::{Line, format_line, parse, parse_line};

#[test]
fn marks_and_unknown_kinds_are_not_packets() -> Result<(), String> {
    assert_eq!(
        parse_line(r#"{"t":12.5,"kind":"mark","label":"scenario 3 start"}"#)?,
        Line::Mark {
            t: 12.5,
            label: "scenario 3 start".into(),
            uid: None
        }
    );
    assert_eq!(
        parse_line(r#"{"t":1.5,"kind":"mark","label":"start-2","uid":33017}"#)?,
        Line::Mark { t: 1.5, label: "start-2".into(), uid: Some(33017) }
    );
    assert_eq!(parse_line(r#"{"t":1.0,"kind":"later","x":1}"#)?, Line::Other);
    assert_eq!(
        parse_line(r#"{"t":2.25,"kind":"spawn","id":25081,"prefab":3208542129,"load":0}"#)?,
        Line::Spawn { t: 2.25, uid: 25081, prefab: 3208542129, load: false, pop: None }
    );
    assert_eq!(
        parse_line(r#"{"t":2.5,"kind":"spawn","id":25082,"prefab":7,"load":0,"pop":1797853112}"#)?,
        Line::Spawn { t: 2.5, uid: 25082, prefab: 7, load: false, pop: Some(1797853112) }
    );
    assert!(parse(r#"{"t":12.5,"kind":"mark","label":"x"}"#).is_err());
    assert!(matches!(
        parse_line(r#"{"t":1,"conn":7,"dir":"in","type":"Tick","len":1,"to":1,"raw":"8f"}"#)?,
        Line::Packet(_)
    ));
    Ok(())
}

#[test]
fn reads_every_recipient_of_a_broadcast() -> Result<(), String> {
    let r = parse(r#"{"t":2,"conn":5,"dir":"out","type":"Effect","len":1,"to":3,"fake":true,"conns":[5,61, 7],"raw":"9f"}"#)?;
    assert_eq!((r.conns, r.raw), (vec![5, 61, 7], vec![0x9f]));
    Ok(())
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
