use super::server_cycle_kick;

#[test]
fn kicks_of_the_server_cycle_come_after_the_frames_packets() {
    for reason in ["InsideTerrain Violation Level 100.25", "FlyHack Violation Level 101", "Idle for 30 minutes", "Unresponsive"] {
        assert!(server_cycle_kick(reason), "{reason}");
    }
}

#[test]
fn kicks_while_a_packet_is_handled_do_not() {
    for reason in [
        "RPC Error in SV_SendSculptureUpdate",
        "Invalid Packet: Player Tick",
        "Packet Flooding: Client Ready",
        "Sent Unhandled Message",
        "Invalid connection state",
        "Kicked: Invalid Position",
        "Kicked: InsideTerrain Violation Level 1",
        "Chatting too fast",
    ] {
        assert!(!server_cycle_kick(reason), "{reason}");
    }
}
