/// The CRC-32 check value, and pinned vanilla `CL_PlayMontageDelayed` args (regress mortar-r3).
#[test]
fn anim_hash_is_crc32() {
    assert_eq!(rsf_server::animal::brain::env::anim_hash("123456789"), 0xCBF4_3926_u32 as i32);
    let hex = |n: &str| rsf_server::animal::brain::env::anim_hash(n).to_le_bytes().iter().map(|b| format!("{b:02x}")).collect::<String>();
    assert_eq!(hex("idle"), "15b524dc");
    assert_eq!(hex("sleeping"), "beeb9106");
}
