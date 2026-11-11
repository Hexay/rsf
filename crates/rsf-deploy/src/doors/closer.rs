//! `DoorCloser`: every flag change of its door re-arms `SendClose` (`Think`); a closer that has
//! children of its own keeps re-arming instead of closing.

use super::{Closer, Door, DoorEnv, open};
use crate::env::traced;

/// port: DoorCloser.Think
pub fn think(env: &mut dyn DoorEnv, c: &Closer) {
    traced(env, "DoorCloser.Think", c.id, &[], |env| env.invoke(c.id, "SendClose", c.delay))
}

/// port: DoorCloser.SendClose — `door`: the parent when it is a door (`SendMessage("CloseRequest")`
/// reaches nothing else).
pub fn send_close(env: &mut dyn DoorEnv, c: &Closer, door: Option<&mut Door>) {
    traced(env, "DoorCloser.SendClose", c.id, &[], |env| {
        if c.has_children {
            env.invoke(c.id, "SendClose", c.delay);
            return;
        }
        if let Some(d) = door {
            open::close_request(env, d);
        }
    })
}
