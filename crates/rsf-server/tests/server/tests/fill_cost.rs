//! What the populations' repeating fills cost on the 1000/12345 map, and that they place the same whatever the queries
//! under them do: run before and after a change, the last line must not differ.

use std::hash::{DefaultHasher, Hash, Hasher};
use std::time::{Duration, Instant};

use crate::entity::spawn::Spawnable;
use crate::entity::{Networkable, Transform};

#[test]
#[ignore = "a measurement: needs out/m2-26139947, out/truth/26139947 and out/physics/26139947"]
fn repeating_fills_cost() {
    let mut sim = super::player_water::boot_with(|c| crate::runtime::read_ahead(c));
    let minutes: u64 = std::env::var("RSF_FILL_MINUTES").ok().and_then(|m| m.parse().ok()).unwrap_or(4);
    let mut slow = Vec::new();
    for tick in 0..minutes * 60 * 10 {
        let now = Duration::from_millis(tick * 100);
        let started = Instant::now();
        sim.step(now, Vec::new());
        let took = started.elapsed();
        if tick > 100 && took > Duration::from_millis(15) {
            slow.push((now.as_secs_f32(), took.as_millis()));
        }
    }
    let world = sim.world_mut();
    let mut placed: Vec<_> = world.query::<(&Networkable, &Spawnable, &Transform)>().iter(world).map(|(n, s, t)| (n.id.0, s.prefab, [t.position.x, t.position.y, t.position.z].map(f32::to_bits))).collect();
    placed.sort_unstable();
    let mut hash = DefaultHasher::new();
    placed.hash(&mut hash);
    println!("slow steps (s, ms): {slow:?}");
    println!("placed {} {:016x}", placed.len(), hash.finish());
}
