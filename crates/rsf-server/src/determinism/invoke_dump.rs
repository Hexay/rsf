//! `+rsf.detinvokes <file>` (`+rsf.detinvokes.all 1` for every frame): ours' lockstep invoke lists in
//! tools/tap InvokeLog's det-invokes.txt line format, "f handler index time method target-type net-id
//! repeat random sender-where", so ours' and vanilla's diff line for line. Taken where InvokeLog's
//! DoTick prefix runs (after `LateUpdate`'s ApplyAdds): the start frame lists everything pending;
//! with `all`, each later frame its due invokes in run order.

use std::collections::HashMap;
use std::fs::File;
use std::io::{BufWriter, Write};
use std::path::Path;

use bevy_ecs::prelude::*;

use crate::entity::Networkable;
use crate::entity::invoke_handler::{InvokeAction, Key};
use crate::entity::invoke_sender::Sender;
use crate::truth::Prefabs;

#[derive(Resource)]
pub struct InvokeDump {
    out: BufWriter<File>,
    all: bool,
    /// The start list's `type/method/place` per key: its unnetworked senders' (groups, puzzle tickers).
    sites: HashMap<Key, String>,
}

/// Starts the dump (`start::install`, before the start frame).
pub fn open(world: &mut World, path: &Path, all: bool) -> Result<(), String> {
    let f = File::create(path).map_err(|e| format!("rsf.detinvokes {}: {e}", path.display()))?;
    world.insert_resource(InvokeDump { out: BufWriter::new(f), all, sites: HashMap::new() });
    Ok(())
}

/// The start list's rows' sites (`start_list::start_invokes`), while a dump is open.
pub fn note_sites<'a>(world: &mut World, rows: impl Iterator<Item = (Key, &'a str)>) {
    if let Some(mut d) = world.get_resource_mut::<InvokeDump>() {
        d.sites.extend(rows.map(|(k, s)| (k, s.to_owned())));
    }
}

/// Whether this frame is dumped: the start frame, or any lockstep frame with `all`.
pub fn wants(world: &World) -> bool {
    let Some(d) = world.get_resource::<InvokeDump>() else { return false };
    let fc = super::start::frame_count(world);
    fc == super::start::FRAME_BASE || (d.all && fc > super::start::FRAME_BASE)
}

/// One handler's lines for this frame (when [`wants`]): `rows` its `curList`, `order` its run order.
pub fn frame(world: &mut World, handler: &str, time: f32, rows: &[(InvokeAction, f32)], order: &[usize]) {
    let f = (super::start::frame_count(world) - super::start::FRAME_BASE) as i64;
    let mut text = String::new();
    for &i in order {
        let Some(&(a, due)) = rows.get(i) else { continue };
        // InvokeLog: `now < due` skips (a NaN due runs), except on the first frame, which lists all
        if time < due && f != 0 {
            continue;
        }
        text += &line(world, f, handler, i, a, due);
    }
    let ok = {
        let mut d = world.resource_mut::<InvokeDump>();
        d.out.write_all(text.as_bytes()).and_then(|()| d.out.flush())
    };
    if let Err(e) = ok {
        tracing::warn!("rsf.detinvokes: {e}");
        world.remove_resource::<InvokeDump>();
    }
}

fn line(world: &World, f: i64, handler: &str, i: usize, a: InvokeAction, due: f32) -> String {
    let e = match a.key.sender {
        Sender::Entity(e) => e,
        // TODO(exact): the point's GameObject path and position, as InvokeOrder.Where has them
        Sender::AiPoint { point, .. } => return row(f, handler, i, a, due, crate::npc::brain::point_type(point), 0, "-"),
    };
    let net = world.get::<Networkable>(e);
    let info = net.and_then(|n| world.resource::<Prefabs>().get(n.prefab_id));
    let (ty, id, at) = match (net, info) {
        (Some(n), Some(p)) => {
            let ty = super::place::log_type(&p.type_name, a.key.method).to_owned();
            // a component's invoke targets the component, not a BaseNetworkable: InvokeLog's id is 0
            let id = if ty == p.type_name { n.id.0 } else { 0 };
            (ty, id, super::place::sender_where(world, e, a.key.method).unwrap_or_else(|| "-".into()))
        }
        // a MonoBehaviour sender (spawn group, puzzle ticker): its start-list site; InvokeLog's id is 0
        _ => unnetworked(world, a).map_or(("-".into(), 0, "-".into()), |(t, p)| (t, 0, p)),
    };
    row(f, handler, i, a, due, &ty, id, &at)
}

#[allow(clippy::too_many_arguments)]
fn row(f: i64, handler: &str, i: usize, a: InvokeAction, due: f32, ty: &str, id: u64, at: &str) -> String {
    format!("{f} {handler} {i} {} {} {ty} {id} {} {} {at}\n", cs_r(due), a.key.method, cs_r(a.repeat), cs_r(a.random))
}

/// An unnetworked sender's type and place, from its `type/method/place` site.
fn unnetworked(world: &World, a: InvokeAction) -> Option<(String, String)> {
    let noted = world.get_resource::<InvokeDump>().and_then(|d| d.sites.get(&a.key).cloned());
    let site = noted.or_else(|| crate::spawn_group::sender_site(world, a.key.sender.entity()?, a.key.method))?;
    let (ty, rest) = site.split_once('/')?;
    let place = rest.strip_prefix(a.key.method)?.strip_prefix('/')?;
    Some((ty.to_owned(), place.to_owned()))
}

/// Mono's `float.ToString("R")`: "G7" when it round-trips, else "G9".
pub fn cs_r(v: f32) -> String {
    if v.is_nan() {
        return "NaN".into();
    }
    if v.is_infinite() {
        return if v > 0.0 { "Infinity" } else { "-Infinity" }.into();
    }
    let g7 = g_format(v, 7);
    if g7.parse::<f32>().is_ok_and(|p| p == v) { g7 } else { g_format(v, 9) }
}

/// .NET "G<p>": `p` significant digits, scientific (`1.5E+07`, `1E-05`) when the exponent is -5 or
/// under, or at least `p`; trailing zeros dropped.
fn g_format(v: f32, p: usize) -> String {
    if v == 0.0 {
        return "0".into();
    }
    let sci = format!("{:.*e}", p - 1, v);
    let (mant, exp) = sci.split_once('e').unwrap_or((&sci, "0"));
    let exp: i32 = exp.parse().unwrap_or(0);
    let trim = |s: &str| if s.contains('.') { s.trim_end_matches('0').trim_end_matches('.').to_owned() } else { s.to_owned() };
    if exp <= -5 || exp >= p as i32 {
        return format!("{}E{}{:02}", trim(mant), if exp < 0 { '-' } else { '+' }, exp.abs());
    }
    let decimals = (p as i32 - 1 - exp).max(0) as usize;
    trim(&format!("{:.*}", decimals, f64::from(v)))
}
