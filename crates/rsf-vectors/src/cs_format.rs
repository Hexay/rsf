//! C# number → text as vanilla's Mono prints it (`ToString()`, `$"{x}"`, `string.Format`): the
//! general format, 7 significant digits for a Single and 15 for a Double — not Rust's shortest
//! round-trip (`1019.5278f` is "1019.528"). Every client-visible float in text goes through here.

/// Mono `Single.ToString()`.
pub fn single(v: f32) -> String {
    general(f64::from(v), 7)
}

/// Mono `Double.ToString()`.
pub fn double(v: f64) -> String {
    general(v, 15)
}

/// Mono `Single.ToString("F<decimals>")` (and `"N<decimals>"` below 1000): the 7-digit decimal
/// rounded half away from zero — not the binary value (`{:.2}` rounds 1.005f's 1.00499999…).
pub fn fixed_single(v: f32, decimals: usize) -> String {
    if !v.is_finite() {
        return single(v);
    }
    let sci = format!("{:.6e}", f64::from(v));
    let Some((mantissa, Ok(exp))) = sci.split_once('e').map(|(m, e)| (m, e.parse::<i32>())) else {
        return format!("{v:.decimals$}");
    };
    let neg = mantissa.starts_with('-');
    let mut ds: Vec<u8> = mantissa.bytes().filter(u8::is_ascii_digit).map(|b| b - b'0').collect();
    // digits before the point: exp + 1 (may be <= 0); keep that many plus `decimals`
    let mut int_len = exp + 1;
    let keep = int_len + decimals as i32;
    if keep < 0 {
        ds.clear();
    } else if (keep as usize) < ds.len() {
        let up = ds[keep as usize] >= 5;
        ds.truncate(keep as usize);
        if up {
            let mut i = ds.len();
            loop {
                if i == 0 {
                    ds.insert(0, 1);
                    int_len += 1;
                    break;
                }
                i -= 1;
                if ds[i] == 9 {
                    ds[i] = 0;
                } else {
                    ds[i] += 1;
                    break;
                }
            }
        }
    }
    // left-pad so the integer part has at least one digit, right-pad the decimals
    let lead = (1 - int_len).max(0) as usize;
    let mut all = vec![0u8; lead];
    all.extend(ds);
    let int_digits = (int_len.max(1)) as usize;
    all.resize(int_digits + decimals, 0);
    let text: String = all.iter().map(|d| char::from(b'0' + d)).collect();
    let (i, f) = text.split_at(int_digits);
    let zero = all.iter().all(|&d| d == 0);
    let sign = if neg && !zero { "-" } else { "" };
    if decimals == 0 { format!("{sign}{i}") } else { format!("{sign}{i}.{f}") }
}

/// Unity `Vector3.ToString()`: `"(x, y, z)"`, each `F2`.
pub fn vector3(v: [f32; 3]) -> String {
    format!("({}, {}, {})", fixed_single(v[0], 2), fixed_single(v[1], 2), fixed_single(v[2], 2))
}

/// `"G<digits>"`: fixed for exponents -5 < e < digits, else `d.dddE+XX`; trailing zeros trimmed,
/// -0 as "0".
fn general(v: f64, digits: usize) -> String {
    if v.is_nan() {
        return "NaN".into();
    }
    if v.is_infinite() {
        return if v > 0.0 { "Infinity" } else { "-Infinity" }.into();
    }
    if v == 0.0 {
        return "0".into();
    }
    let sci = format!("{v:.*e}", digits - 1);
    let Some((mantissa, Ok(exp))) = sci.split_once('e').map(|(m, e)| (m, e.parse::<i32>())) else {
        return format!("{v}");
    };
    let sign = if mantissa.starts_with('-') { "-" } else { "" };
    let all: String = mantissa.chars().filter(char::is_ascii_digit).collect();
    let ds = all.trim_end_matches('0');
    if exp <= -5 || exp >= digits as i32 {
        let (head, tail) = ds.split_at(1);
        let frac = if tail.is_empty() { String::new() } else { format!(".{tail}") };
        let esign = if exp < 0 { '-' } else { '+' };
        return format!("{sign}{head}{frac}E{esign}{:02}", exp.abs());
    }
    let s = if exp < 0 {
        format!("0.{}{ds}", "0".repeat((-exp - 1) as usize))
    } else {
        let int_len = exp as usize + 1;
        if ds.len() <= int_len {
            format!("{ds}{}", "0".repeat(int_len - ds.len()))
        } else {
            format!("{}.{}", &ds[..int_len], &ds[int_len..])
        }
    };
    format!("{sign}{s}")
}

#[cfg(test)]
mod tests {
    use super::{double, fixed_single, single, vector3};

    #[test]
    fn mono_fixed() {
        assert_eq!(fixed_single(1.005, 2), "1.01");
        assert_eq!(fixed_single(2.675, 2), "2.68");
        assert_eq!(fixed_single(0.004, 2), "0.00");
        assert_eq!(fixed_single(-0.004, 2), "0.00");
        assert_eq!(fixed_single(9.995, 2), "10.00");
        assert_eq!(fixed_single(-12.5, 0), "-13");
        assert_eq!(fixed_single(0.5, 0), "1");
        assert_eq!(fixed_single(1234.5678, 1), "1234.6");
        assert_eq!(fixed_single(0.0, 2), "0.00");
        assert_eq!(vector3([1.0, -2.5, 300.125]), "(1.00, -2.50, 300.13)");
    }

    /// Vanilla's replies, data/scenarios/cs-format.txt rows f20, f21 (Vector3 F2) and f30 (G7).
    #[test]
    fn captured_rows() {
        assert_eq!(vector3([1.005, 2.675, -0.004]), "(1.01, 2.68, 0.00)");
        assert_eq!(vector3([9.995, -12.505, 300.125]), "(10.00, -12.51, 300.13)");
        assert_eq!(single(12.345_679), "12.34568");
    }

    #[test]
    fn mono_single() {
        assert_eq!(single(1019.5278), "1019.528");
        assert_eq!(single(56.194443), "56.19444");
        assert_eq!(single(19.833334), "19.83333");
        assert_eq!(single(1020.0), "1020");
        assert_eq!(single(-1.0), "-1");
        assert_eq!(single(0.1), "0.1");
        assert_eq!(single(0.0001), "0.0001");
        assert_eq!(single(0.00001), "1E-05");
        assert_eq!(single(12345678.0), "1.234568E+07");
        assert_eq!(single(1e20), "1E+20");
    }

    #[test]
    fn mono_double() {
        assert_eq!(double(0.1), "0.1");
        assert_eq!(double(1.0 / 3.0), "0.333333333333333");
        assert_eq!(double(f64::from(0.1f32)), "0.100000001490116");
        assert_eq!(double(1e15), "1E+15");
        assert_eq!(double(123456789012345.0), "123456789012345");
    }
}
