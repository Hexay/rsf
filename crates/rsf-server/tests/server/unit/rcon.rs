use rsf_server::rcon::*;

#[test]
fn weak_or_empty_passwords_disable_rcon() {
    for p in ["", "changeme", "PASSWORD", "123456"] {
        assert!(!password_allowed(p), "{p}");
    }
    assert!(password_allowed("short"));
    assert!(password_allowed("a-long-password"));
}
