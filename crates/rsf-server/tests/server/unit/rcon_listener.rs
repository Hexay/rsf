use std::net::IpAddr;
use std::time::{Duration, Instant};

use rsf_server::rcon::listener::*;

#[test]
fn limiter_caps_per_ip_and_bursts() {
    let mut l = Limiter::default();
    let (a, b): (IpAddr, IpAddr) = ("1.1.1.1".parse().unwrap(), "2.2.2.2".parse().unwrap());
    let t = Instant::now();
    assert!((0..2).all(|_| l.try_add(a, 500, 2, t)));
    assert!(!l.try_add(a, 500, 2, t), "per-IP cap");
    l.remove(a);
    assert!(l.try_add(a, 500, 2, t));
    assert!(!l.try_add(a, 500, 9, t), "fifth attempt inside the 5 s window");
    assert!(l.try_add(a, 500, 9, t + Duration::from_secs(6)));
    assert!(!l.try_add(b, 3, -1, t), "total cap");
}
