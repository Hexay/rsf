use rsf_physics::{quat, v3};
use rsf_server::truth::color_swap::ColorSwapLookup;
use rsf_server::truth::env_volumes::*;
use rsf_server::truth::spawn_points::*;
use rsf_server::truth::world_bounds::MonumentTags;

#[test]
fn spawn_points_registry() {
    let j = r#"{"boot":[{"type":"Motorbike","points":[
        {"$type":"VehicleSpawnPoint","$path":"m.prefab/P1","position":["3f800000","40000000","40400000"],"rotation":["00000000","00000000","00000000","3f800000"],
         "playerCheckMargin":2.0,"dropToGround":false,"randomRot":true,"randomRotSnapDegrees":90.0,"spawnEffect":null,
         "useCustomBoundsCheckMask":true,"customBoundsCheckMask":256,"customBoundsCheckScale":0.5},
        null,
        {"$type":"RadialSpawnPoint","$path":"r","position":["00000000","00000000","00000000"],"rotation":["00000000","00000000","00000000","3f800000"],
         "playerCheckMargin":3.0,"radius":10.0,"randomYAxisOffsetEnabled":true,"yAxisOffsetMin":-1.0,"yAxisOffsetMax":2.0,
         "xRotationEnabled":false,"xRotationMin":-180.0,"xRotationMax":180.0,"yRotationEnabled":true,"yRotationMin":-90.0,"yRotationMax":90.0,
         "zRotationEnabled":false,"zRotationMin":-180.0,"zRotationMax":180.0}]}],"now":[]}"#;
    let r = SpawnPointRegistry::from_json(j).unwrap();
    let pts = r.points("Motorbike").unwrap();
    let p = pts[0].as_ref().unwrap();
    assert_eq!((p.position, p.rotation), (v3(1.0, 2.0, 3.0), quat(0.0, 0.0, 0.0, 1.0)));
    assert_eq!((p.random_rot, p.random_rot_snap_degrees, p.drop_to_ground), (true, 90.0, false));
    assert_eq!(p.bounds_check, Some((true, 256, 0.5)));
    assert!(pts[1].is_none());
    let radial = pts[2].as_ref().unwrap().radial.as_ref().unwrap();
    assert_eq!((radial.radius, radial.y_offset), (10.0, Some((-1.0, 2.0))));
    assert_eq!(radial.rotation[1], (true, -90.0, 90.0));
    assert!(pts[2].as_ref().unwrap().bounds_check.is_none());
    assert!(r.points("Tugboat").is_none());
    assert_eq!(spawn_points_file(2000, 2026), "spawnpoints.2000.2026.json");
}

#[test]
fn env_volumes_scene_and_prefabs() {
    let one = r#"["3f800000","3f800000","3f800000"]"#;
    let zero = r#"["00000000","00000000","00000000"]"#;
    let id = r#"["00000000","00000000","00000000","3f800000"]"#;
    let scene = format!(
        r#"{{"volumes":[{{"$path":"cave/Trigger","$active":true,"$entity":null,"type":2049,"networkType":0,"center":{zero},"size":{one},
        "isDynamic":false,"layer":18,"collider":{{"type":"BoxCollider","enabled":true,"isTrigger":true,"center":{zero},"size":{one}}},
        "position":{one},"rotation":{id},"lossyScale":{one}}},
        {{"$path":"lab/V","$active":false,"$entity":"x.prefab","type":64,"networkType":1,"center":{zero},"size":{one},"isDynamic":true,"layer":0,
        "collider":null,"position":{zero},"rotation":{id},"lossyScale":{one}}}]}}"#
    );
    let s = EnvVolumes::from_json(&scene).unwrap();
    assert_eq!(s.volumes[0].env_type, 2049);
    assert_eq!(s.volumes[0].collider, Some((VolumeCollider::Box { center: v3(0.0, 0.0, 0.0), size: v3(1.0, 1.0, 1.0) }, true)));
    assert_eq!((s.volumes[1].entity.as_deref(), s.volumes[1].collider.as_ref(), s.volumes[1].is_dynamic), (Some("x.prefab"), None, true));
    let prefabs = format!(
        r#"{{"prefabs":[{{"path":"lift.prefab","prefabID":7,"volumes":[{{"$path":"Vol","$activeSelf":true,"type":2,"networkType":0,
        "center":{zero},"size":{one},"isDynamic":true,"layer":18,"collider":{{"type":"SphereCollider","enabled":true,"isTrigger":true,"center":{zero},"radius":"40000000"}},
        "localPosition":{one},"localRotation":{id},"localScale":{one}}}]}}]}}"#
    );
    let p = EnvVolumePrefabs::from_json(&prefabs).unwrap();
    assert_eq!(p.get(7)[0].collider, Some((VolumeCollider::Sphere { center: v3(0.0, 0.0, 0.0), radius: 2.0 }, true)));
    assert!(p.get(8).is_empty());
    assert_eq!(env_volumes_file(1000, 12345), "envvolumes.1000.12345.json");
}

#[test]
fn color_swap_lookup() {
    let j = r#"{"present":true,"datasets":[{"identifier":"A","clientConVar":"client.a","entries":[{"nameEnglish":"Red"},{"nameEnglish":"Blue"}]},
        {"identifier":"B","clientConVar":"","entries":[]}],
        "entities":[{"dataset":"A","prefabID":10},{"dataset":"missing","prefabID":11},{"dataset":"B","prefabID":null},
                    {"dataset":"B","prefabID":12},{"dataset":"B","prefabID":10},{"dataset":"A","prefabID":13}]}"#;
    let c = ColorSwapLookup::from_json(j).unwrap();
    assert_eq!(c.dataset_of(10).unwrap().entries, ["Red", "Blue"]);
    assert!(c.dataset_of(11).is_none());
    assert_eq!(c.dataset_of(12).unwrap().identifier, "B");
    // the repeated 10 throws in vanilla's build: 13 never lands
    assert!(c.dataset_of(13).is_none());
    assert_eq!(c.dataset("A").unwrap().client_convar, "client.a");
    assert!(ColorSwapLookup::from_json(r#"{"present":false}"#).unwrap().datasets.is_empty());
}

#[test]
fn monument_tags_display_phrase() {
    let j = r#"{"monuments":[{"alive":true,"$root":"a","position":["00000000","00000000","00000000"],"displayToken":"harbor","displayEnglish":"Harbor"},
        {"alive":false}],"tags":[]}"#;
    let t = MonumentTags::from_json(j).unwrap();
    assert_eq!(t.display, [Some(("harbor".to_owned(), "Harbor".to_owned())), None]);
}
