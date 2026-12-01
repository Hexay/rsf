use rsf_physics::v3;
use rsf_server::truth::world_bounds::*;

#[test]
fn world_bounds_valid_bounds() {
    let j = r#"{"present":true,"center":["00000000","00000000","00000000"],"extents":["44fa0000","44fa0000","44fa0000"],"tutorialBoundsSize":"43c80000"}"#;
    let b = ValidBoundsData::from_json(j).unwrap();
    assert_eq!(b.world_bounds, Some((v3(0.0, 0.0, 0.0), v3(2000.0, 2000.0, 2000.0))));
    assert_eq!(b.tutorial_bounds_size, 400.0);
    let none = ValidBoundsData::from_json(r#"{"present":false,"tutorialBoundsSize":"43c80000"}"#).unwrap();
    assert_eq!(none.world_bounds, None);
    assert_eq!(valid_bounds_file(1000, 12345), "validbounds.1000.12345.json");
}

#[test]
fn world_bounds_monument_tags() {
    let j = r#"{"monuments":[{"alive":true,"$root":"a.prefab","position":["3f800000","00000000","40000000"]},{"alive":false}],
        "tags":[{"$path":"a.prefab/vol","position":["3f800000","00000000","40000000"],"autoFindMonument":true,"attached":null,"closest":0},
                {"$path":"b","position":["00000000","00000000","00000000"],"autoFindMonument":false,"attached":0,"closest":null}]}"#;
    let t = MonumentTags::from_json(j).unwrap();
    assert_eq!(t.monuments, [Some(v3(1.0, 0.0, 2.0)), None]);
    assert_eq!(t.roots[0], "a.prefab");
    assert!(t.tags[0].auto_find_monument);
    assert_eq!((t.tags[0].attached, t.tags[0].closest), (None, Some(0)));
    assert_eq!((t.tags[1].attached, t.tags[1].closest), (Some(0), None));
    assert_eq!(monument_tags_file(2000, 2026), "monumenttags.2000.2026.json");
}
