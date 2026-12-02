use rsf_server::building::monument_tag::*;
use rsf_server::truth::world_bounds::{MonumentTags, monument_tags_file};

const TRUTH: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../out/truth/26139947");

/// Our FindClosest against vanilla's recorded answer for every tag, on both dumped worlds.
#[test]
fn find_closest_matches_vanilla() {
    for (size, seed) in [(1000, 12345), (2000, 2026)] {
        let Ok(text) = std::fs::read_to_string(format!("{TRUTH}/{}", monument_tags_file(size, seed))) else {
            return eprintln!("skip: no monumenttags.{size}.{seed}.json");
        };
        let mut tags = MonumentTags::from_json(&text).unwrap();
        assert!(!tags.tags.is_empty());
        let mut auto = 0;
        for t in &mut tags.tags {
            assert_eq!(find_closest(&tags.monuments, t.position), t.closest, "{size}.{seed} {}", t.path);
            if t.auto_find_monument && t.attached.is_none() {
                auto += 1;
                assert_eq!(get_attached_monument(t, &tags.monuments), t.closest, "{}", t.path);
            }
        }
        assert!(auto > 0, "{size}.{seed}: no unattached autoFindMonument tag");
    }
}
