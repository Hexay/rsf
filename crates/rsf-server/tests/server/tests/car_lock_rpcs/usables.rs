//! `BaseVehicleModule.RPC_Use`: a rider's armoured window and the cockpit's central locking switch.

use super::*;
use crate::base::flags::{self, RESERVED2, RESERVED3};
use crate::vehicle::conditionals::data::ModuleData;

const USE: &str = "BaseVehicleModule.RPC_Use";

/// The locked car, its cockpit with a right window and a switch.
fn armoured() -> Car {
    let mut c = Car::locked();
    let module = json!({"sliding": [{"collider": "Window_R_COL", "flag": RESERVED3}],
        "buttons": [{"collider": "CentralLockingInteraction", "type": "ModularCarCentralLockingSwitch"}]});
    let data = ModuleData::from_json(&json!({"modules": {"cockpit": module}}), |_| Some(COCKPIT));
    c.world().insert_resource(data);
    c
}

fn seated(c: &mut Car) {
    let (car, me, seat) = (c.car, c.me, c.seat);
    assert!(lock::try_add_player(c.world(), car, 7));
    crate::vehicle::mount::mount_player(c.world(), me, seat, NEAR);
    assert!(mounted_on(c.world(), seat) == Some(me));
}

#[test]
fn a_rider_slides_the_window_and_flips_the_central_lock() {
    let mut c = armoured();
    seated(&mut c);
    let (car, cockpit) = (c.car, c.cockpit);
    for open in [true, false] {
        c.send(cockpit, USE, Some("window_r_col"));
        assert_eq!(flags::has(c.world(), cockpit, RESERVED3), open);
    }
    let locked = flags::has(c.world(), car, RESERVED2);
    c.send(cockpit, USE, Some("CentralLockingInteraction"));
    assert_eq!(flags::has(c.world(), car, RESERVED2), !locked);
    c.send(cockpit, USE, Some("Window_L_COL"));
    assert!(!flags::has(c.world(), cockpit, RESERVED3), "no such collider here");
}

#[test]
fn nobody_outside_the_car_uses_its_window() {
    let mut c = armoured();
    let (car, cockpit) = (c.car, c.cockpit);
    assert!(lock::try_add_player(c.world(), car, 7));
    c.send(cockpit, USE, Some("Window_R_COL"));
    assert!(!flags::has(c.world(), cockpit, RESERVED3));
}
