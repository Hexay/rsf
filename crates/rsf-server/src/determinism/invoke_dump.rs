//! `+rsf.detinvokes <file>` (`+rsf.detinvokes.all 1` for every frame): ours' lockstep invoke lists in
//! tools/tap InvokeLog's det-invokes.txt line format, "f handler index time method target-type net-id
//! repeat random sender-where", so ours' and vanilla's diff line for line. Taken where InvokeLog's
//! DoTick prefix runs (after `LateUpdate`'s ApplyAdds): the start frame lists everything pending;
//! with `all`, each later frame its due invokes in run order.

use std::fs::File;
use std::io::{BufWriter, Write};
use std::path::Path;

use bevy_ecs::prelude::*;

use crate::entity::Networkable;
use crate::entity::invoke_handler::InvokeAction;
use crate::truth::Prefabs;

#[derive(Resource)]
pub struct InvokeDump {
    out: BufWriter<File>,
    all: bool,
}

/// Starts the dump (`start::install`, before the start frame).
pub fn open(world: &mut World, path: &Path, all: bool) -> Result<(), String> {
    let f = File::create(path).map_err(|e| format!("rsf.detinvokes {}: {e}", path.display()))?;
    world.insert_resource(InvokeDump { out: BufWriter::new(f), all });
    Ok(())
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
    let net = world.get::<Networkable>(a.key.sender);
    let info = net.and_then(|n| world.resource::<Prefabs>().get(n.prefab_id));
    let ty = info.map_or("-", |p| super::place::sender_type(&p.type_name, a.key.method));
    // a component's invoke targets the component, not a BaseNetworkable: InvokeLog's id is 0
    let id = match (net, info) {
        (Some(n), Some(p)) if ty == p.type_name => n.id.0,
        _ => 0,
    };
    let at = super::place::sender_where(world, a.key.sender).unwrap_or_else(|| "-".into());
    format!("{f} {handler} {i} {} {} {ty} {id} {} {} {at}\n", cs_r(due), a.key.method, cs_r(a.repeat), cs_r(a.random))
}

/// Mono's `float.ToString("R")`: "G7" when it round-trips, else "G9".
fn cs_r(v: f32) -> String {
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

#[cfg(test)]
mod tests {
    use super::cs_r;

    #[test]
    fn formats_as_mono_r() {
        for (v, s) in [(0.1f32, "0.1"), (-1.0, "-1"), (0.0, "0"), (30.0, "30"), (1e-5, "1E-05"), (1e-4, "0.0001"),(12_345_678.0, "12345678"), (0.03125, "0.03125"), (f32::NAN, "NaN")] {
            assert_eq!(cs_r(v), s, "{v}");
        }
    }
}
