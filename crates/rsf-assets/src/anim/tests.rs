use super::*;

#[test]
fn crc32_check_value() {
    assert_eq!(crc32(""), 0);
    assert_eq!(crc32("123456789"), 0xcbf4_3926);
}

#[test]
fn paths_bind_relative_to_the_avatar_root() {
    let paths = || {
        [
            ("", 0),
            ("Bear_LOD0", 1),
            ("bear", 2),
            ("bear/Pelvis", 3),
            ("bear/Pelvis/tail", 4),
        ]
        .map(|(p, v)| (p.to_string(), v))
    };
    let skeleton = ["", "Bear_LOD0", "Pelvis", "Pelvis/tail"].map(crc32);
    let idx = PathIndex::new(paths(), &skeleton);
    assert_eq!(idx.root, "bear");
    assert_eq!(idx.get(crc32("Pelvis/tail")), Some(4));
    assert_eq!(idx.get(crc32("")), Some(2));
    assert_eq!(idx.get(crc32("Bear_LOD0")), None, "outside the avatar root");
    let flat = PathIndex::new(paths(), &[]);
    assert_eq!(flat.root, "", "no avatar: the Animator");
    assert_eq!(flat.get(crc32("bear/Pelvis")), Some(3));
    assert_eq!(flat.get(crc32("Pelvis")), None);
    let tie = ["", "Pelvis"].map(crc32);
    let two = [("a/Pelvis", 1), ("a", 2), ("a/b", 3), ("a/b/Pelvis", 4)];
    let idx = PathIndex::new(two.map(|(p, v)| (p.to_string(), v)), &tie);
    assert_eq!(idx.root, "a", "ties go to the shallowest");
}

fn frame(time: f32, keys: &[(u32, [f32; 4])]) -> Vec<u32> {
    let mut w = vec![time.to_bits(), keys.len() as u32];
    for (curve, c) in keys {
        w.push(*curve);
        w.extend(c.map(f32::to_bits));
    }
    w
}

#[test]
fn streamed_frames_split_into_curves_and_evaluate_cubics() -> std::io::Result<()> {
    let mut data = frame(-f32::MAX, &[(0, [0.0, 0.0, 0.0, 5.0]), (1, [0.0; 4])]);
    data.extend(frame(0.0, &[(0, [1.0, 0.0, 2.0, 5.0])]));
    data.extend(frame(1.0, &[(0, [0.0, 0.0, 0.0, 8.0]), (1, [0.0, 0.0, 1.0, 3.0])]));
    let curves = parse_streamed(&data, 2)?;
    assert_eq!(curves[0].len(), 3);
    assert_eq!(curves[1].len(), 2);
    let c = Curves {
        streamed: curves,
        ..Curves::default()
    };
    let mut out = Vec::new();
    c.sample(-1.0, &mut out);
    assert_eq!(out, vec![5.0, 0.0], "the -FLT_MAX key holds");
    c.sample(0.5, &mut out);
    assert_eq!(out, vec![0.125 + 1.0 + 5.0, 0.0]);
    c.sample(1.5, &mut out);
    assert_eq!(out, vec![8.0, 3.5]);
    assert!(parse_streamed(&data, 1).is_err(), "curve index out of range");
    assert!(parse_streamed(&data[..data.len() - 1], 2).is_err(), "truncated");
    Ok(())
}

#[test]
fn dense_frames_interpolate_linearly_and_clamp() {
    let c = Curves {
        dense: Dense {
            frames: 3,
            curves: 2,
            rate: 10.0,
            begin: 1.0,
            samples: vec![0.0, 10.0, 1.0, 20.0, 3.0, 40.0],
        },
        constant: vec![7.0],
        ..Curves::default()
    };
    let mut out = Vec::new();
    c.sample(1.15, &mut out);
    assert!((out[0] - 2.0).abs() < 1e-5 && (out[1] - 30.0).abs() < 1e-4, "{out:?}");
    assert_eq!(out[2], 7.0);
    c.sample(0.0, &mut out);
    assert_eq!(&out[..2], &[0.0, 10.0]);
    c.sample(9.0, &mut out);
    assert_eq!(&out[..2], &[3.0, 40.0]);
}

#[test]
fn looping_time_wraps_and_one_shots_hold() {
    let mut clip = Clip {
        name: String::new(),
        start: 0.5,
        stop: 2.5,
        looping: true,
        curves: Curves::default(),
        channels: Vec::new(),
        other_bindings: 0,
    };
    assert!((clip.time_at(4.5) - 1.0).abs() < 1e-6);
    assert!((clip.time_at(-0.5) - 2.0).abs() < 1e-6);
    clip.looping = false;
    assert_eq!(clip.time_at(10.0), 2.5);
}
