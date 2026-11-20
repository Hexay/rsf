#[test]
fn rich_text_is_escaped_with_zero_width_spaces() {
    assert_eq!(rsf_server::conn::chat::escape_rich_text("<b>a\\"), "<\u{200b}b\u{200b}>a\\\u{200b}");
}
