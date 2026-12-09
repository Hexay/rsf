//! `ConsoleSystem.Arg`: a command's arguments and their typed getters.

/// `ConsoleSystem.Arg`'s `SplitQuotesStrings(16)`.
pub fn split_args(s: &str) -> Vec<String> {
    split_quotes_strings(s, 16)
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Sep {
    Space,
    Single,
    Double,
}

/// port: StringExtensions.SplitQuotesStrings(string,int) (GatherStringQuoteSplits) — white space separates;
/// a `"…"` token loses its quotes (an unclosed one is re-read space-separated from after the
/// quote), a `'…'` token keeps them; `\"` becomes `"`; at most `max` tokens.
#[crate::probe::hit]
pub fn split_quotes_strings(input: &str, max: usize) -> Vec<String> {
    let s: Vec<char> = input.chars().collect();
    let ws = |i: usize| s[i].is_whitespace();
    let mut found: Vec<(usize, usize)> = Vec::new();
    let start = |pos: &mut usize| -> (Sep, usize) {
        match s[*pos] {
            '\'' => (Sep::Single, *pos),
            '"' => (Sep::Double, *pos + 1),
            '\\' if s.get(*pos + 1) == Some(&'"') => {
                *pos += 1;
                (Sep::Space, *pos)
            }
            _ => (Sep::Space, *pos),
        }
    };
    let mut i = 0;
    while i < s.len() && ws(i) {
        i += 1;
    }
    if s.is_empty() || max == 0 || i == s.len() {
        return Vec::new();
    }
    let (mut sep, mut pos) = start(&mut i);
    let mut len: Option<usize> = None;
    i += 1;
    loop {
        let mut done = i >= s.len();
        if !done {
            let hit = match sep {
                Sep::Space => ws(i),
                Sep::Single => s[i] == '\'',
                Sep::Double => s[i] == '"' && i > 0 && s[i - 1] != '\\',
            };
            if hit {
                let mut end = if sep == Sep::Single { i } else { i - 1 };
                while end > pos && ws(end) {
                    end -= 1;
                }
                len = Some(end + 1 - pos);
                if found.len() + 1 == max {
                    done = true;
                } else if i < s.len() - 1 {
                    let mut j = i + 1;
                    while j < s.len() && ws(j) {
                        j += 1;
                    }
                    if j >= s.len() {
                        done = true;
                    } else {
                        found.push((pos, end + 1 - pos));
                        (sep, pos) = start(&mut j);
                        len = None;
                        i = j;
                    }
                }
            }
            if !done {
                i += 1;
                continue;
            }
        }
        if let Some(n) = len {
            found.push((pos, n));
            break;
        }
        if sep == Sep::Space {
            let mut end = s.len() - 1;
            while end > pos && ws(end) {
                end -= 1;
            }
            found.push((pos, end + 1 - pos));
            break;
        }
        sep = Sep::Space;
        i = pos;
    }
    found
        .into_iter()
        .map(|(p, n)| s[p..p + n].iter().collect::<String>().replace("\\\"", "\""))
        .collect()
}

/// port: StringBuilderExtensions.QuoteSafe — `"…"` with each `"` escaped.
#[crate::probe::hit]
pub fn quote_safe(s: &str) -> String {
    format!("\"{}\"", s.replace('"', "\\\""))
}

/// `ConsoleSystem.Arg.Args` with `GetString` / `GetInt` / `GetFloat` / `GetUInt64` / `GetBool`.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Args(pub Vec<String>);

impl Args {
    pub fn parse(s: &str) -> Self {
        Self(split_args(s))
    }

    /// `GetString(i)` with the default "".
    pub fn get(&self, i: usize) -> &str {
        self.get_or(i, "")
    }

    /// `GetString(i, def)`: `def` only when the argument is missing (an empty one is "").
    pub fn get_or<'a>(&'a self, i: usize, def: &'a str) -> &'a str {
        self.0.get(i).map_or(def, String::as_str)
    }

    /// port: ConsoleSystem.Arg.GetTimestamp — a number with an optional unit suffix
    /// (s/m/h/d/w/M/Y, default hours); 1..=315360000 is relative to `now`, anything else is
    /// taken as an absolute epoch (so saved expiries and -1 read back unchanged).
    #[crate::probe::hit]
    pub fn timestamp(&self, i: usize, def: i64, now: i64) -> i64 {
        let s = self.get(i);
        if s.is_empty() {
            return def;
        }
        let mut unit = 3600;
        let mut num = s;
        if let Some(last) = s.chars().last().filter(|c| s.chars().count() > 1 && c.is_alphabetic()) {
            unit = match last {
                's' => 1,
                'm' => 60,
                'd' => 86_400,
                'w' => 604_800,
                'M' => 2_592_000,
                'Y' => 31_536_000,
                _ => 3600,
            };
            num = &s[..s.len() - last.len_utf8()];
        }
        match num.parse::<i64>() {
            Ok(v) if v > 0 && v <= 315_360_000 => now + v * unit,
            Ok(v) => v,
            Err(_) => def,
        }
    }

    /// port: ConsoleSystem.Arg.GetInt — Mono `int.TryParse` (rsf-vectors `cs_parse::int32`);
    /// `def` when missing, empty or unparsed.
    #[crate::probe::hit]
    pub fn int(&self, i: usize, def: i32) -> i32 {
        rsf_vectors::cs_parse::int32(self.get(i)).unwrap_or(def)
    }

    /// port: ConsoleSystem.Arg.GetUInt64 — Mono `ulong.TryParse` (rsf-vectors `cs_parse::uint64`).
    #[crate::probe::hit]
    pub fn uint64(&self, i: usize, def: u64) -> u64 {
        rsf_vectors::cs_parse::uint64(self.get(i)).unwrap_or(def)
    }

    /// port: ConsoleSystem.Arg.GetFloat — Mono `float.TryParse` (rsf-vectors `cs_parse::single`);
    /// `def` when missing, empty or unparsed.
    #[crate::probe::hit]
    pub fn float(&self, i: usize, def: f32) -> f32 {
        rsf_vectors::cs_parse::single(self.get(i)).unwrap_or(def)
    }

    /// port: ConsoleSystem.Arg.GetVector3 — [`to_vector3`]; `def` when missing or empty.
    #[crate::probe::hit]
    pub fn vector3(&self, i: usize, def: [f32; 3]) -> [f32; 3] {
        match self.get(i) {
            "" => def,
            s => to_vector3(s),
        }
    }

    pub fn bool(&self, i: usize) -> bool {
        let s = self.get(i);
        !(s.is_empty()
            || s == "0"
            || ["f", "false", "no", "none", "null"]
                .iter()
                .any(|f| s.eq_ignore_ascii_case(f)))
    }

    /// port: ConsoleSystem.Arg.HasArg — `remove` drops every occurrence.
    #[crate::probe::hit]
    pub fn has_arg(&mut self, value: &str, remove: bool) -> bool {
        let found = self.0.iter().any(|a| a == value);
        if found && remove {
            self.0.retain(|a| a != value);
        }
        found
    }
}

/// port: StringExtensions.ToVector3(StringView) — rsf-vectors `cs_parse::to_vector3`.
#[crate::probe::hit]
pub fn to_vector3(s: &str) -> [f32; 3] {
    rsf_vectors::cs_parse::to_vector3(s)
}

/// port: StringExtensions.ToFloat(StringView,float) — the default 0:`(float)` of Mono `decimal.TryParse`, else 0.
#[crate::probe::hit]
pub fn to_float(s: &str) -> f32 {
    rsf_vectors::cs_parse::to_float(s, 0.0)
}

/// port: StringExtensions.ToInt(StringView,int) — the default 0:the decimal truncated, clamped to int's range, else 0.
#[crate::probe::hit]
pub fn to_int(s: &str) -> i32 {
    rsf_vectors::cs_parse::decimal(s).map_or(0, |d| d.trunc().clamp(i32::MIN.into(), i32::MAX.into()) as i32) // clamp-ok: i32::MIN..=i32::MAX consts
}
