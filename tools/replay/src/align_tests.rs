#[test]
fn a_gun_signal_shifted_into_the_next_window_cancels_across_roles() {
    let mut missing = vec!["rpc signalfromserverex(target)".to_owned()];
    let mut extra = vec!["rpc signalfromserverex(held)".to_owned(), "rpc x(own)".to_owned()];
    crate::shifts::cancel(&mut missing, &mut extra);
    assert!(missing.is_empty());
    assert_eq!(extra, ["rpc x(own)"]);
}

fn act(t: f64, missing: &[&str], extra: &[&str]) -> super::Action {
    let v = |s: &[&str]| s.iter().map(|k| (*k).to_owned()).collect();
    super::Action {
        n: 0,
        label: "ConsoleCommand".into(),
        target: None,
        vanilla_t: t,
        ours_t: t,
        vanilla: Vec::new(),
        ours: Vec::new(),
        vanilla_sent: Vec::new(),
        ours_sent: Vec::new(),
        missing: v(missing),
        extra: v(extra),
        allowed: Vec::new(),
        unmapped: None,
        payload: None,
        log: Vec::new(),
        upstream: None,
        replies: Default::default(),
    }
}

#[test]
fn a_response_shifted_across_a_burst_cancels_but_not_beyond_it() {
    let chat = "console chat.add";
    let mut a = [
        act(0.100, &[chat], &[]),
        act(0.101, &[], &[]),
        act(0.102, &[], &[chat]),
        act(0.300, &[], &[chat]),
    ];
    crate::shifts::shift_neighbours(&mut a);
    assert!(a[0].missing.is_empty() && a[2].extra.is_empty());
    assert_eq!(a[3].extra, [chat]);
}
