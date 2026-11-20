use std::net::IpAddr;
use std::time::Instant;

use rsf_server::rcon::bans::*;

#[test]
fn networks_parse_and_match() {
    let n = IpNetwork::parse("10.1.2.3/8").unwrap();
    assert_eq!(n.to_string(), "10.1.2.3/8");
    assert!(n.contains("10.200.0.1".parse().unwrap()));
    assert!(!n.contains("11.0.0.1".parse().unwrap()));
    assert!(IpNetwork::parse("0.0.0.0/0").unwrap().contains("1.2.3.4".parse().unwrap()));
    assert!(IpNetwork::parse("1.2.3.4/33").is_none());
    assert!(IpNetwork::parse("::1").is_none());
    let one = IpNetwork::parse("127.0.0.1").unwrap();
    assert!(one.contains("::ffff:127.0.0.1".parse().unwrap()));
    assert!(!one.contains("127.0.0.2".parse().unwrap()));
}

#[test]
fn five_failures_ban_until_the_duration_passes() {
    let mut b = Bans::default();
    let ip: IpAddr = "1.2.3.4".parse().unwrap();
    let t = Instant::now();
    assert!(!(0..4).any(|_| b.record_failure(ip, t)));
    assert!(b.record_failure(ip, t));
    assert!(b.is_banned(ip, t));
    assert!(!b.is_banned(ip, t + BAN_DURATION));
    assert!(!b.record_failure(ip, t), "attempts reset with the ban");
}

#[test]
fn unban_removes_networks_and_failures() {
    let mut b = Bans::default();
    let net = IpNetwork::parse("5.6.7.8").unwrap();
    b.ban(net);
    assert!(b.is_banned("5.6.7.8".parse().unwrap(), Instant::now()));
    assert!(b.unban("5.6.7.8", net));
    assert!(!b.unban("5.6.7.8", net));
}
