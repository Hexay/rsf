//! `ConsoleSystem.Arg`: a client command's arguments and their typed getters.

/// `StringExtensions.SplitQuotesStrings`: space-separated, double quotes group (and are
/// stripped). TODO: `maxCount` 16 (GatherStringQuoteSplits) is not applied.
pub fn split_args(s: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let (mut quoted, mut any) = (false, false);
    for ch in s.chars() {
        match ch {
            '"' => {
                quoted = !quoted;
                any = true;
            }
            c if c.is_whitespace() && !quoted => {
                if any || !cur.is_empty() {
                    out.push(std::mem::take(&mut cur));
                }
                any = false;
            }
            c => cur.push(c),
        }
    }
    if any || !cur.is_empty() {
        out.push(cur);
    }
    out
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
        self.0.get(i).map_or("", String::as_str)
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
    fn has_arg_removes_every_occurrence() {
        let mut a = Args::parse("wood --silent 10 --silent");
        assert!(a.has_arg("--silent", true));
        assert_eq!(a.0, ["wood", "10"]);
        assert!(!a.has_arg("--silent", false));
    }
}
