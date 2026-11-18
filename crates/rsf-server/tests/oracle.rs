//! Generic oracle rows (data/oracle, docs/truth/TRUTH-EXTRACTOR.md § Oracle) against the server's ports.
#![allow(clippy::unwrap_used)]

use rsf_physics::{Quat, Vec3, quat as quat_of, v3};
use rsf_server::math::{mathf, rot};
use rsf_server::metabolism::sun::{Sky, celestials};
use rsf_vectors::oracle::{Oracle, Out, Row, check, f32_of};

fn vec3(r: &Row, i: usize) -> Vec3 {
    let [x, y, z] = r.vec3(i);
    v3(x, y, z)
}

fn quat(q: Quat) -> Vec<Out> {
    vec![Out::F32(q.x), Out::F32(q.y), Out::F32(q.z), Out::F32(q.w)]
}

#[test]
fn mathf_repeat() {
    check("mathf-repeat", |_, r| Some(vec![Out::F32(mathf::repeat(r.f32(0), r.f32(1)))])).unwrap().assert();
}

#[test]
fn mathf_delta_angle() {
    check("mathf-delta-angle", |_, r| Some(vec![Out::F32(mathf::delta_angle(r.f32(0), r.f32(1)))])).unwrap().assert();
}

#[test]
fn quaternion_look_rotation() {
    check("quaternion-look-rotation", |_, r| Some(quat(rot::look_rotation(vec3(r, 0), vec3(r, 3))))).unwrap().assert();
}

#[test]
fn quaternionex_look_rotation_forced_up() {
    check("quaternionex-look-rotation-forced-up", |_, r| Some(quat(rot::look_rotation_forced_up(vec3(r, 0), vec3(r, 3))))).unwrap().assert();
}

#[test]
fn quaternionex_look_rotation_forced_up_spawn() {
    use rsf_server::math::Vec3 as SVec3;
    check("quaternionex-look-rotation-forced-up", |_, r| {
        let v = |i| SVec3::new(r.f32(i), r.f32(i + 1), r.f32(i + 2));
        let q = rsf_server::spawn::quat::Quat::look_rotation_forced_up(v(0), v(3));
        Some(vec![Out::F32(q.x), Out::F32(q.y), Out::F32(q.z), Out::F32(q.w)])
    })
    .unwrap()
    .assert();
}

fn sky(o: &Oracle) -> Sky {
    let s = |p: &str| o.state(0, p);
    let v = |p: &str| v3(f32_of(&s(p)[0]), f32_of(&s(p)[1]), f32_of(&s(p)[2]));
    let q = s("Components.DomeTransform.rotation");
    Sky {
        latitude: f32_of(s("World.Latitude")),
        longitude: f32_of(s("World.Longitude")),
        utc: f32_of(s("World.UTC")),
        dome_position: v("Components.DomeTransform.position"),
        dome_rotation: quat_of(f32_of(&q[0]), f32_of(&q[1]), f32_of(&q[2]), f32_of(&q[3])),
        dome_scale: v("Components.DomeTransform.lossyScale"),
    }
}

#[test]
fn tod_celestials() {
    check("tod-celestials", |o, r| {
        let sky = sky(o);
        let sun = celestials(&sky, (r.i64(0) as i32, r.i64(1) as i32, r.i64(2) as i32), r.f32(3));
        let p = sun.world_position(&sky);
        Some(vec![Out::F32(sun.zenith), Out::F32(sun.azimuth), Out::F32(sun.lerp), Out::F32(p.x), Out::F32(p.y), Out::F32(p.z)])
    })
    .unwrap()
    .assert();
}
