use rsf_server::rand::shared::*;
use rsf_server::determinism::census::Draw;

fn draw(key: &str, n: u32) -> Draw {
    Draw { f: 0, site: key.into(), key: key.into(), s0: [n; 4], ent: 0, unspanned: false }
}

#[test]
fn an_owner_skips_other_npcs_draws() {
    let fill = vec![Draw { ent: 7, ..draw("T", 1) }, Draw { ent: 9, ..draw("T", 2) }, draw("T", 3)];
    let mut s = Shared::new(1, 0, fill);
    s.owner = 9;
    s.seek(0, "T", 1);
    assert_eq!(s.g.s, [2; 4]);
    s.seek(0, "T", 1);
    assert_eq!(s.g.s, [3; 4], "an unowned draw fits anyone");
    s.owner = 0;
    s.seek(0, "T", 1);
    assert_eq!(s.g.s, [1; 4]);
}

#[test]
fn a_call_takes_each_of_its_draws() {
    let fill = vec![draw("V", 1), draw("V", 2), draw("V", 3), draw("X", 4), draw("V", 5)];
    let mut s = Shared::new(1, 0, fill);
    s.seek(0, "V", 3);
    assert_eq!(s.g.s, [1; 4]);
    s.seek(0, "V", 1);
    assert_eq!(s.g.s, [5; 4], "the first call's three draws are taken");
}

#[test]
fn the_key_index_seeks_as_the_linear_scan() {
    let mut x = 0x2545_f491_u64;
    let mut rnd = |m: u64| {
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        x % m
    };
    let keys = ["A", "B", "C", SERVER_UPDATE];
    let fill: Vec<Draw> = (0..3000u32)
        .map(|n| Draw { f: i64::from(n / 600), ent: rnd(3), ..draw(keys[rnd(4) as usize], n) })
        .collect();
    let (mut lin, mut idx) = (Shared::new(1, 0, fill.clone()), Shared::new(1, 0, fill));
    lin.index_min = usize::MAX;
    idx.index_min = 0;
    let mut f = 0;
    for step in 0..4000 {
        f = (f + i64::from(rnd(50) == 0)).min(5);
        let call_f = if rnd(40) == 0 { f + 1 } else { f };
        let (key, n, owner, queue) = (keys[rnd(3) as usize], rnd(4) as usize, rnd(3), rnd(97) == 0);
        for s in [&mut lin, &mut idx] {
            s.owner = owner;
            if queue {
                s.queue_draws(call_f as u64);
            } else {
                s.seek(call_f, key, n);
            }
        }
        assert_eq!((lin.g.s, lin.next, &lin.taken), (idx.g.s, idx.next, &idx.taken), "step {step}");
    }
}

#[test]
fn queue_draws_are_the_last_update_run() {
    let u = SERVER_UPDATE;
    let fill = vec![draw(u, 1), draw("AI", 2), draw(u, 3), draw(u, 4), draw("Junk", 5)];
    let mut s = Shared::new(1, 0, fill);
    assert_eq!(s.queue_draws(0), vec![[3; 4], [4; 4]]);
    assert!(s.queue_draws(0).is_empty(), "taken");
}
