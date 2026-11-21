//! C# string formatting of numbers as vanilla's Mono prints them in console replies.

/// Mono `Single.ToString()` (`"G"`, 7 significant digits): fixed for exponents -4..=6, else
/// `d.ddddddE+XX`; trailing zeros trimmed, -0 as "0".
pub fn single(v: f32) -> String {
    if v.is_nan() {
        return "NaN".into();
    }
    if v.is_infinite() {
        return if v > 0.0 { "Infinity" } else { "-Infinity" }.into();
    }
    if v == 0.0 {
        return "0".into();
    }
    let sci = format!("{v:.6e}");
    let Some((mantissa, Ok(exp))) = sci.split_once('e').map(|(m, e)| (m, e.parse::<i32>())) else {
        return format!("{v}");
    };
    let neg = mantissa.starts_with('-');
    let digits: String = mantissa.chars().filter(char::is_ascii_digit).collect();
    let digits = digits.trim_end_matches('0');
    let sign = if neg { "-" } else { "" };
    if !(-4..7).contains(&exp) {
        let (head, tail) = digits.split_at(1);
        let frac = if tail.is_empty() { String::new() } else { format!(".{tail}") };
        let esign = if exp < 0 { '-' } else { '+' };
        return format!("{sign}{head}{frac}E{esign}{:02}", exp.abs());
    }
    let s = if exp < 0 {
        format!("0.{}{digits}", "0".repeat((-exp - 1) as usize))
    } else {
        let int_len = exp as usize + 1;
        if digits.len() <= int_len {
            format!("{digits}{}", "0".repeat(int_len - digits.len()))
        } else {
            format!("{}.{}", &digits[..int_len], &digits[int_len..])
        }
    };
    format!("{sign}{s}")
}

#[cfg(test)]
mod tests {
    use super::single;

    #[test]
    fn mono_g() {
        assert_eq!(single(1019.5278), "1019.528");
        assert_eq!(single(56.194443), "56.19444");
        assert_eq!(single(19.833334), "19.83333");
        assert_eq!(single(1020.0), "1020");
        assert_eq!(single(7.0), "7");
        assert_eq!(single(-1.0), "-1");
        assert_eq!(single(0.0001), "0.0001");
        assert_eq!(single(0.00001), "1E-05");
        assert_eq!(single(12345678.0), "1.234568E+07");
        assert_eq!(single(1e20), "1E+20");
    }
}
