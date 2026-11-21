//! `IOEntity._processQueues` as a vector static: one id array per queue type, null for a
//! destroyed entity still queued (ProcessQueue's IsValid skips it; 0 in the graph).

use serde_json::{Map, Value};

use crate::graph::{Io, QUEUE_ORDER};

pub const PATH: &str = "IOEntity._processQueues";

pub fn read(io: &Io) -> Value {
    let mut q = Map::new();
    for t in QUEUE_ORDER {
        q.insert(t.name().to_string(), Value::Array(io.queues[t as usize].iter().map(|&x| if x == 0 { Value::Null } else { Value::from(x) }).collect()));
    }
    Value::Object(q)
}

/// Replaces every queue with `v`'s (a missing type empties it).
pub fn set(io: &mut Io, v: &Value) -> Result<(), String> {
    let q = v.as_object().ok_or("queues: not an object")?;
    for t in QUEUE_ORDER {
        let mut ids = std::collections::VecDeque::new();
        for id in q.get(t.name()).and_then(Value::as_array).into_iter().flatten() {
            ids.push_back(if id.is_null() { 0 } else { id.as_u64().ok_or("queue member")? });
        }
        io.queues[t as usize] = ids;
    }
    Ok(())
}
