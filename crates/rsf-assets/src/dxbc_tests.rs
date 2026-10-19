use super::*;

/// A container with one RDEF chunk: one cbuffer (`_Color` float4 at 16) and one texture.
fn sample() -> Vec<u8> {
    let mut rdef = vec![0u8; 256];
    let put = |b: &mut Vec<u8>, at: usize, v: u32| b[at..at + 4].copy_from_slice(&v.to_le_bytes());
    put(&mut rdef, 0, 1); // cb count
    put(&mut rdef, 4, 60); // cb offset
    put(&mut rdef, 8, 1); // bind count
    put(&mut rdef, 12, 28); // bind offset
    rdef[16] = 0;
    rdef[17] = 5;
    rdef[18..20].copy_from_slice(&0xFFFFu16.to_le_bytes());
    put(&mut rdef, 24, 200); // creator
    put(&mut rdef, 28, 210); // binding name
    put(&mut rdef, 32, 2);
    put(&mut rdef, 40, 4);
    put(&mut rdef, 48, 3); // slot
    put(&mut rdef, 52, 1);
    put(&mut rdef, 60, 220); // cb name
    put(&mut rdef, 64, 1);
    put(&mut rdef, 68, 84); // var offset
    put(&mut rdef, 72, 32);
    put(&mut rdef, 84, 230); // var name
    put(&mut rdef, 88, 16);
    put(&mut rdef, 92, 16);
    put(&mut rdef, 96, 2);
    put(&mut rdef, 100, 124); // type
    rdef[124..136].copy_from_slice(&[1, 0, 3, 0, 1, 0, 4, 0, 0, 0, 0, 0]);
    for (at, s) in [
        (200, "test"),
        (210, "_MainTex"),
        (220, "$Globals"),
        (230, "_Color"),
    ] {
        rdef[at..at + s.len()].copy_from_slice(s.as_bytes());
    }
    let mut c = b"DXBC".to_vec();
    c.extend([0u8; 16]);
    c.extend(1u32.to_le_bytes());
    let total = 36 + 8 + rdef.len();
    c.extend((total as u32).to_le_bytes());
    c.extend(1u32.to_le_bytes());
    c.extend(36u32.to_le_bytes());
    c.extend(b"RDEF");
    c.extend((rdef.len() as u32).to_le_bytes());
    c.extend(rdef);
    c
}

#[test]
fn parses_rdef_and_finds_prefixed_containers() -> io::Result<()> {
    let c = sample();
    let mut prefixed = vec![9u8; 6];
    prefixed.extend(&c);
    prefixed.extend([7u8; 5]);
    assert_eq!(find_container(&prefixed), Some(&c[..]));
    let ch = chunks(&c)?;
    let r = parse_rdef(ch[0].1)?;
    assert_eq!(r.target, "ps_5_0");
    assert_eq!(r.bindings[0].name, "_MainTex");
    assert_eq!(r.bindings[0].slot, 3);
    let v = &r.buffers[0].variables[0];
    assert_eq!(
        (v.name.as_str(), v.offset, v.cols, v.used),
        ("_Color", 16, 4, true)
    );
    assert!(describe(&c)?.contains("+16"));
    Ok(())
}
