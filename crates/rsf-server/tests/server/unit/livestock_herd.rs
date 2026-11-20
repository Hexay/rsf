use rsf_server::livestock::herd::*;

#[test]
fn only_single_fsm_flag_bits_are_applied() {
    assert_eq!(fsm_bit(0x1_0000), Some(0x1_0000));
    assert_eq!(fsm_bit(0x2_0000), None, "the yield flag is a timer's");
    assert_eq!(fsm_bit(0x1_0000 | 0x8_0000), None);
}
