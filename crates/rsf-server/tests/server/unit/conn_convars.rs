use rsf_server::conn::convars::*;

#[test]
fn values_print_as_their_type() {
    assert_eq!(parse(Kind::Int, "3.9"), "3");
    assert_eq!(parse(Kind::Int, "x"), "0");
    assert_eq!(parse(Kind::Float, "0.50"), "0.5");
    assert_eq!(parse(Kind::Bool, "true"), "True");
    assert_eq!(parse(Kind::Bool, "0"), "False");
    assert_eq!(quote_safe(r#"a"b"#), r#""a\"b""#);
}
