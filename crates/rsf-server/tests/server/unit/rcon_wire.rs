use std::net::IpAddr;

use rsf_server::rcon::wire::*;

#[test]
fn response_fields_in_vanilla_order() {
    let j = Response::new("hi", 7, LogType::Generic, Some("")).to_json();
    assert_eq!(&*j, "{\n  \"Message\": \"hi\",\n  \"Identifier\": 7,\n  \"Type\": \"Generic\",\n  \"Stacktrace\": \"\"\n}");
    assert!(Response::new("x", -1, LogType::Chat, None).to_json().contains("\"Stacktrace\": null"));
}

#[test]
fn commands_parse_like_newtonsoft() {
    let ip: IpAddr = "127.0.0.1".parse().unwrap();
    let c = Command::parse(r#"{"Identifier":7,"Message":"banlistex","Name":"WebRcon"}"#, 1, ip).unwrap();
    assert_eq!((c.identifier, c.message.as_str(), c.name.as_str()), (7, "banlistex", "WebRcon"));
    let c = Command::parse(r#"{"identifier":"12","message":"status"}"#, 1, ip).unwrap();
    assert_eq!((c.identifier, c.message.as_str(), c.name.as_str()), (12, "status", ""));
    assert!(Command::parse("status", 1, ip).is_none());
    assert!(Command::parse(r#"{"Identifier":3000000000}"#, 1, ip).is_none());
}

/// Newtonsoft 13 (the install's Newtonsoft.Json.dll): `ReadAsString` keeps a number's token text,
/// `ReadAsInt32` rejects fractions, null throws for the int.
#[test]
fn command_numbers_keep_their_json_text() {
    let ip: IpAddr = "127.0.0.1".parse().unwrap();
    let c = Command::parse(r#"{"Identifier":-0,"Message":1.50,"Name":1E3}"#, 1, ip).unwrap();
    assert_eq!((c.identifier, c.message.as_str(), c.name.as_str()), (0, "1.50", "1E3"));
    let c = Command::parse(r#"{"Identifier":" 4 ","Message":true}"#, 1, ip).unwrap();
    assert_eq!((c.identifier, c.message.as_str()), (4, "true"));
    assert!(Command::parse(r#"{"Identifier":1.0}"#, 1, ip).is_none());
    assert!(Command::parse(r#"{"Identifier":null}"#, 1, ip).is_none());
}
