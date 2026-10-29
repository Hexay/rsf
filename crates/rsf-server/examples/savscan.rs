// Temporary: list a .sav's mission map markers and the records with given uids.
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let sav = rsf_server::world::sav::load(std::path::Path::new(&a[1])).unwrap();
    let uids: Vec<u64> = a[2..].iter().map(|s| s.parse().unwrap()).collect();
    for e in &sav.entities {
        let bn = e.base_networkable.as_ref();
        let uid = bn.map(|b| b.uid.0).unwrap_or(0);
        let prefab = bn.map(|b| b.prefab_id).unwrap_or(0);
        if let Some(m) = e.mission_map_marker.as_deref() {
            println!("marker uid {uid} prefab {prefab} {m:?}");
        }
        if uids.contains(&uid) {
            println!("uid {uid} prefab {prefab}");
        }
    }
}
