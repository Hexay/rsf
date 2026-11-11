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

/// port: StringExtensions.SplitQuotesStrings (GatherStringQuoteSplits) — white space separates;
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

    pub fn int(&self, i: usize, def: i32) -> i32 {
        self.get(i).parse().unwrap_or(def)
    }

    pub fn uint64(&self, i: usize, def: u64) -> u64 {
        self.get(i).parse().unwrap_or(def)
    }

    pub fn float(&self, i: usize, def: f32) -> f32 {
        self.get(i).parse().unwrap_or(def)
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

/// port: StringExtensions.ToVector3(StringView) — `x,y,z` or `x y z` (parentheses trimmed);
/// fewer than three parts is the zero vector. Each part is [`to_float`].
#[crate::probe::hit]
pub fn to_vector3(s: &str) -> [f32; 3] {
    let seps: &[char] = &[' ', ','];
    let s = s.trim_matches(&['(', ')', ' '][..]);
    let Some((x, rest)) = s.split_once(seps) else {
        return [0.0; 3];
    };
    let rest = rest.trim_matches(seps);
    let Some((y, z)) = rest.split_once(seps) else {
        return [0.0; 3];
    };
    [x, y, z].map(|p| to_float(p.trim_matches(seps)))
}

/// port: StringExtensions.ToFloat(StringView) — through `decimal.TryParse` (`NumberStyles.Number`):
/// surrounding white space, one leading or trailing sign, thousands commas before the point, no
/// exponent, NaN or infinity; anything else, or past decimal's range, is 0.
#[crate::probe::hit]
pub fn to_float(s: &str) -> f32 {
    to_decimal(s).unwrap_or(0.0) as f32
}

/// `decimal.TryParse` as [`to_float`] describes it; `None` when it fails.
pub fn to_decimal(s: &str) -> Option<f64> {
    const DECIMAL_MAX: f64 = 7.922_816_251_426_434e28;
    let s = s.trim();
    let (neg, body) = match s.strip_prefix('-').or_else(|| s.strip_suffix('-')) {
        Some(b) => (true, b),
        None => (false, s.strip_prefix('+').or_else(|| s.strip_suffix('+')).unwrap_or(s)),
    };
    let (int, frac) = body.split_once('.').unwrap_or((body, ""));
    let digits: String = int.chars().filter(|&c| c != ',').collect();
    let ok = |d: &str| d.chars().all(|c| c.is_ascii_digit());
    if digits.is_empty() && frac.is_empty() || !ok(&digits) || !ok(frac) || int.starts_with(',') {
        return None;
    }
    match format!("{digits}.{frac}0").parse::<f64>() {
        Ok(v) if v <= DECIMAL_MAX => Some(if neg { -v } else { v }),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn to_vector3_parses_like_decimal_try_parse() {
        assert_eq!(to_vector3("1,2.5,-3"), [1.0, 2.5, -3.0]);
        assert_eq!(to_vector3("(1 2 3)"), [1.0, 2.0, 3.0]);
        assert_eq!(to_vector3("1,2"), [0.0; 3]);
        // tools/fuzz: no NaN, infinity or exponent gets through; the third part is the rest.
        assert_eq!(to_vector3("1e38,1e38,1e38 NaN,NaN,NaN 0"), [0.0; 3]);
        assert_eq!(to_vector3("NaN,inf,5"), [0.0, 0.0, 5.0]);
        assert_eq!(to_vector3("1,2,3,4"), [1.0, 2.0, 34.0]);
        assert_eq!(to_float("99999999999999999999999999999"), 0.0);
        assert_eq!(to_float(" 7- "), -7.0);
    }

    #[test]
    fn quoted_arguments_group_and_lose_their_quotes() {
        let a = Args::parse(r#""605467368" "1" wood  "a b""#);
        assert_eq!(a.0, ["605467368", "1", "wood", "a b"]);
        assert_eq!(a.int(0, 0), 605_467_368);
        assert_eq!(a.int(9, 7), 7);
        assert_eq!(a.float(1, 0.5), 1.0);
    }

    #[test]
    fn split_quotes_strings_matches_vanilla() {
        assert_eq!(split_args(r#"banid 1 "a \"b\"" "" -1"#), ["banid", "1", r#"a "b""#, "", "-1"]);
        assert_eq!(split_args("'it is' x"), ["'it is'", "x"]);
        assert_eq!(split_args(r#"a "open end"#), ["a", "open", "end"]);
        assert_eq!(split_args(r#""  padded  " x"#), ["  padded", "x"]);
        assert_eq!(split_args(&"a ".repeat(20)).len(), 16);
        assert!(split_args("   ").is_empty());
    }

    #[test]
    fn timestamps_are_relative_up_to_ten_years() {
        let a = |s: &str| Args::parse(s);
        assert_eq!(a("2").timestamp(0, -1, 1000), 1000 + 7200);
        assert_eq!(a("30m").timestamp(0, -1, 1000), 1000 + 1800);
        assert_eq!(a("1700000000").timestamp(0, -1, 1000), 1_700_000_000);
        assert_eq!(a("-1").timestamp(0, 0, 1000), -1);
        assert_eq!(a("x").timestamp(0, 5, 1000), 5);
        assert_eq!(a("").timestamp(1, 5, 1000), 5);
    }

    #[test]
    fn has_arg_removes_every_occurrence() {
        let mut a = Args::parse("wood --silent 10 --silent");
        assert!(a.has_arg("--silent", true));
        assert_eq!(a.0, ["wood", "10"]);
        assert!(!a.has_arg("--silent", false));
    }
}
