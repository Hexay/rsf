//! A viewer's subscription pass entering a group a hidden puppet is about to step into.

use std::time::Duration;

use bevy_ecs::prelude::*;

use super::{Event, Puppets, at, entity, pose};
use crate::entity::saved::LimitNetworking;
use crate::sim::SimTime;

/// How far ahead a step still counts as the pass's frame (vanilla's sends trail the frame start).
const LEAD: Duration = Duration::from_millis(10);

/// Hidden puppets whose next step joins `group` within `LEAD` join it now, unsent. Vanilla's first
/// send of such a puppet is this pass's group snapshot (car2-damage boar 26438: pass 7.4367, send
/// 7.4385); no viewer had `group` before, or the pins would hold an earlier send.
pub fn unhide_entering(world: &mut World, group: u32) {
    let Some(start) = world.get_resource::<Puppets>().and_then(|p| p.start) else {
        return;
    };
    let horizon = world.resource::<SimTime>().now + LEAD;
    let due: Vec<u64> = world.resource::<Puppets>().list.iter().filter_map(|a| {
        let (t, ev) = a.events.front()?;
        matches!(ev, Event::Step(s) if s.group == Some(group) && at(start, *t) <= horizon).then_some(a.uid)
    }).collect();
    for uid in due {
        let Some(e) = entity(world, uid).filter(|&e| world.get::<LimitNetworking>(e).is_some()) else { continue };
        let step = {
            let mut p = world.resource_mut::<Puppets>();
            let Some(a) = p.list.iter_mut().find(|a| a.uid == uid) else { continue };
            a.begun = true;
            a.events.pop_front()
        };
        if let Some((_, Event::Step(s))) = step {
            pose(world, e, &s, false);
        }
    }
}
