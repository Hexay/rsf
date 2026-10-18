//! Prefab id → asset path, from the truth extractor's `stringpool.json` (`"byId": [[id, "path"], …]`).

use std::collections::HashMap;
use std::io;

pub fn read_stringpool(json: &str) -> io::Result<HashMap<u32, String>> {
    let bad = |m: &str| io::Error::new(io::ErrorKind::InvalidData, format!("stringpool.json: {m}"));
    let start = json.find("\"byId\"").ok_or_else(|| bad("no byId"))?;
    let mut s = Scanner {
        b: json.as_bytes(),
        at: start + 6,
    };
    s.expect(b':')
        .and_then(|_| s.expect(b'['))
        .ok_or_else(|| bad("byId is not an array"))?;
    let mut out = HashMap::new();
    loop {
        s.skip_ws();
        match s.peek() {
            Some(b']') => return Ok(out),
            Some(b',') => s.at += 1,
            Some(b'[') => {
                s.at += 1;
                let id = s.number().ok_or_else(|| bad("entry id"))?;
                s.expect(b',').ok_or_else(|| bad("entry comma"))?;
                let path = s.string().ok_or_else(|| bad("entry path"))?;
                s.expect(b']').ok_or_else(|| bad("entry end"))?;
                out.insert(id as u32, path);
            }
            _ => return Err(bad("unexpected byte in byId")),
        }
    }
}

struct Scanner<'a> {
    b: &'a [u8],
    at: usize,
}

impl Scanner<'_> {
    fn peek(&self) -> Option<u8> {
        self.b.get(self.at).copied()
    }

    fn skip_ws(&mut self) {
        while self.peek().is_some_and(|c| c.is_ascii_whitespace()) {
            self.at += 1;
        }
    }

    fn expect(&mut self, c: u8) -> Option<()> {
        self.skip_ws();
        (self.peek() == Some(c)).then(|| self.at += 1)
    }

    fn number(&mut self) -> Option<i64> {
        self.skip_ws();
        let start = self.at;
        while self.peek().is_some_and(|c| c == b'-' || c.is_ascii_digit()) {
            self.at += 1;
        }
        std::str::from_utf8(&self.b[start..self.at])
            .ok()?
            .parse()
            .ok()
    }

    fn string(&mut self) -> Option<String> {
        self.expect(b'"')?;
        let mut out = Vec::new();
        loop {
            let c = self.peek()?;
            self.at += 1;
            match c {
                b'"' => return String::from_utf8(out).ok(),
                b'\\' => {
                    let e = self.peek()?;
                    self.at += 1;
                    match e {
                        b'n' => out.push(b'\n'),
                        b't' => out.push(b'\t'),
                        b'u' => {
                            let hex =
                                std::str::from_utf8(self.b.get(self.at..self.at + 4)?).ok()?;
                            let ch = char::from_u32(u32::from_str_radix(hex, 16).ok()?)?;
                            self.at += 4;
                            out.extend_from_slice(ch.to_string().as_bytes());
                        }
                        other => out.push(other),
                    }
                }
                other => out.push(other),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_pairs_and_escapes() {
        let json = r#"{ "byId": [ [ 101602, "assets/a.prefab" ], [7, "assets/b\"c\\dA.prefab"] ], "byName": {} }"#;
        let ids = read_stringpool(json).unwrap_or_default();
        assert_eq!(
            ids.get(&101602).map(String::as_str),
            Some("assets/a.prefab")
        );
        assert_eq!(
            ids.get(&7).map(String::as_str),
            Some("assets/b\"c\\dA.prefab")
        );
    }
}
