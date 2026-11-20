use rsf_server::console::text::*;

#[test]
fn durations_read_like_vanilla() {
    assert_eq!(format_seconds_long(59), "59 seconds");
    assert_eq!(format_seconds_long(7200), "2 hours");
    assert_eq!(format_seconds_long(3599), "59 minutes");
    assert_eq!(format_seconds_long(47 * 3600), "47 hours");
    assert_eq!(format_seconds_long(49 * 3600), "2 days");
    assert_eq!(format_seconds_long(86_400 * 30), "30 days");
}

#[test]
fn table_pads_each_column_to_its_widest_cell() {
    let mut t = TextTable::new(&["id", "name"]);
    t.add_row(vec!["1234".into(), "x".into()]);
    assert_eq!(t.to_string(), "id   name \n1234 x    \n");
}
