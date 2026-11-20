use rsf_server::plugins::effects::days_from_civil;

#[test]
fn civil_days_match_the_clock_epoch() {
    assert_eq!(days_from_civil(1, 1, 1), 0);
    assert_eq!(days_from_civil(1970, 1, 1), 719_162);
    assert_eq!(days_from_civil(2024, 2, 29), 738_944);
    assert_eq!(days_from_civil(2024, 3, 1) - days_from_civil(2024, 2, 1), 29);
}
