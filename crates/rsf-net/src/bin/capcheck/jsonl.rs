//! Reader for the tap's flat JSONL records (tools/tap/src/TapWriter.cs). Values are strings
//! without escapes, numbers or booleans; that is all the tap writes.

pub struct Record {
    pub conn: u64,
    pub dir: String,
    pub ty: String,
    pub raw: Vec<u8>,
}

pub fn parse(line: &str) -> Result<Record, String> {
    let body = line
        .trim()
        .strip_prefix('{')
        .and_then(|s| s.strip_suffix('}'))
        .ok_or("not an object")?;
    let (mut conn, mut dir, mut ty, mut raw) = (None, None, None, None);
    let mut rest = body;
    while !rest.is_empty() {
        let (key, after) = quoted(rest)?;
        let after = after.strip_prefix(':').ok_or("missing ':'")?;
        let (value, after) = if after.starts_with('"') {
            quoted(after)?
        } else {
            let end = after.find(',').unwrap_or(after.len());
            (&after[..end], &after[end..])
        };
        match key {
            "conn" => conn = Some(value.parse::<u64>().map_err(|e| format!("conn: {e}"))?),
            "dir" => dir = Some(value.to_owned()),
            "type" => ty = Some(value.to_owned()),
            "raw" => raw = Some(unhex(value)?),
            _ => {}
        }
        rest = after.strip_prefix(',').unwrap_or(after);
    }
    Ok(Record {
        conn: conn.ok_or("no conn")?,
        dir: dir.ok_or("no dir")?,
        ty: ty.ok_or("no type")?,
        raw: raw.ok_or("no raw")?,
    })
}

fn quoted(s: &str) -> Result<(&str, &str), String> {
    let s = s.strip_prefix('"').ok_or("expected '\"'")?;
    let end = s.find('"').ok_or("unterminated string")?;
    Ok((&s[..end], &s[end + 1..]))
}

#[cfg(test)]
#[test]
fn parses_a_tap_line() -> Result<(), String> {
    let r = parse(
        r#"{"t":1.5,"conn":18446744072328424364,"dir":"out","type":"GroupEnter","len":5,"to":1,"fake":true,"raw":"9f01000000"}"#,
    )?;
    assert_eq!(r.conn, 18446744072328424364);
    assert_eq!((r.dir.as_str(), r.ty.as_str()), ("out", "GroupEnter"));
    assert_eq!(r.raw, [0x9f, 1, 0, 0, 0]);
    Ok(())
}

fn unhex(s: &str) -> Result<Vec<u8>, String> {
    if !s.len().is_multiple_of(2) {
        return Err("odd hex length".into());
    }
    (0..s.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&s[i..i + 2], 16).map_err(|e| format!("hex: {e}")))
        .collect()
}
