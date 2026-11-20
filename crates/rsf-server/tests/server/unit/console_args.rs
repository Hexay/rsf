use rsf_server::console_args::*;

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
