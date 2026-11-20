use rsf_server::truth::usernames::*;

/// 76561190000000001 % int.MaxValue = 665320447; vanilla's corpse of that bot: list[778 of 5163].
#[test]
fn get_wraps_the_userid_into_the_list() {
    let names = RandomUsernames::from_json(r#"{"RandomUsernames": ["a", "b", "c", "d"]}"#).unwrap();
    assert_eq!(names.get(76_561_190_000_000_001), "d");
    assert_eq!(names.get(76_561_190_000_000_002), "a");
    assert_eq!(RandomUsernames::default().get(5), "");
}
