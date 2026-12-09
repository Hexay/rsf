use std::path::PathBuf;

use rsf_server::persist::Persist;
use rsf_server::persist::write::*;

#[test]
fn backups_shift_newest_first_and_keep_at_most_the_count() {
    let dir = PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/../../out/persist"))
        .join(format!("test-backups-{}", std::process::id()));
    _ = std::fs::remove_dir_all(&dir);
    let path = dir.join("w.sav");
    for n in 0..4u8 {
        write_file(&path, &[n], 2).unwrap();
    }
    let read = |p: PathBuf| std::fs::read(p).unwrap();
    assert_eq!(read(path.clone()), vec![3]);
    assert_eq!(read(numbered(&path, 1)), vec![2]);
    assert_eq!(read(numbered(&path, 2)), vec![1]);
    assert!(!numbered(&path, 3).exists());
    assert!(!dir.join("w.sav.new").exists());
    _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn header_round_trips_through_the_reader() {
    let p = Persist {
        path: None,
        interval: 600.0,
        backups: 2,
        last_save: 0.0,
        extra: crate::world::sav::SaveExtraData {
            wipe_id: Some("1a4d31af5bf84adab2928728eed78539".into()),
            discovered_livestock_specials: Some(Vec::new()),
        },
        created: 1_792_832_140,
        epoch0: 0.0,
        loaded: false,
        ..Default::default()
    };
    let h = header(&p);
    let json = br#"{"WipeId":"1a4d31af5bf84adab2928728eed78539","DiscoveredLivestockSpecials":[]}"#;
    assert_eq!(&h[5..6], &[json.len() as u8]);
    assert_eq!(&h[6..6 + json.len()], json);
    let sav = crate::world::sav::from_bytes(&h).unwrap();
    assert_eq!(sav.extra, Some(p.extra));
    assert_eq!(sav.created, Some(p.created));
}
