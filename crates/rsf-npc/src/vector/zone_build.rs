//! A zone vector's recorded state → [`Zone`]: `movePointArray.*` / `coverPointArray.*` (points
//! as `{iid, pos, r, wait}`, interned as handles), their `currentUser` / parent-active /
//! `forward` / `coverDot` columns, and `grid.Cells.*.{Move,Cover}Points.Items`.

use std::collections::HashMap;

use serde_json::Value;

use super::oracle::Oracle;
use super::value::{f, v3};
use crate::zone::{CoverPoint, MovePoint, Zone};
use crate::zone_grid::{Cell, Grid, MAX_POINTS};

/// The tap's collection cap (`ProbeValue.MaxItems`): a list this long may be cut.
const MAX_ITEMS: usize = 256;

pub struct ZoneState {
    pub zone: Zone,
    pub users: HashMap<u64, Option<u64>>,
}

type Get<'a> = &'a dyn Fn(&str) -> Option<Value>;

fn list(get: Get, k: &str) -> Result<Vec<Value>, String> {
    let l = get(k).and_then(|x| x.as_array().cloned()).unwrap_or_default();
    if l.len() >= MAX_ITEMS {
        return Err(format!("{k}: {} items, at the probe cap", l.len()));
    }
    Ok(l)
}

pub fn build(o: &mut Oracle, get: Get, cover: bool) -> Result<ZoneState, String> {
    let kind = if cover { "coverPointArray" } else { "movePointArray" };
    let pts = list(get, &format!("{kind}.*"))?;
    let col = |c: &str| list(get, &format!("{kind}.*.{c}"));
    let users = col("currentUser")?;
    let mut st = ZoneState { zone: Zone::default(), users: HashMap::new() };
    let mut by_iid = HashMap::new();
    let (active, forward, dot) = if cover {
        (Vec::new(), col("transform.forward")?, col("coverDot")?)
    } else {
        (col("transform.parent.gameObject.activeSelf")?, Vec::new(), Vec::new())
    };
    for (i, p) in pts.iter().enumerate() {
        let id = o.handle(p).ok_or_else(|| format!("{kind}[{i}] not a point"))?;
        by_iid.insert(id, i);
        st.users.insert(id, users.get(i).and_then(Value::as_u64));
        let pos = o.points.get(id).map(|q| q.pos).unwrap_or_default();
        if cover {
            let forward = forward.get(i).and_then(v3).ok_or("cover forward")?;
            st.zone.covers.push(CoverPoint { id, pos, forward, cover_dot: dot.get(i).map_or(0.0, f) });
        } else {
            st.zone.moves.push(MovePoint { id, pos, active: active.get(i).and_then(Value::as_bool).unwrap_or(false) });
        }
    }
    st.zone.grid = grid(o, get, cover, &by_iid)?;
    Ok(st)
}

fn grid(o: &mut Oracle, get: Get, cover: bool, by_iid: &HashMap<u64, usize>) -> Result<Option<Grid>, String> {
    let Some(cell_size) = get("grid.CellSize").and_then(|x| x.as_i64()) else { return Ok(None) };
    let i = |k: &str| get(k).and_then(|x| x.as_i64()).map(|x| x as i32).ok_or_else(|| format!("no {k}"));
    let (x_count, z_count) = (i("grid.xCellCount")?, i("grid.zCellCount")?);
    let origin = get("grid.origin").as_ref().and_then(v3).ok_or("no grid.origin")?;
    let items = list(get, &format!("grid.Cells.*.{}.Items", if cover { "CoverPoints" } else { "MovePoints" }))?;
    if items.len() != (x_count * z_count) as usize {
        return Err(format!("grid: {} cells recorded, {x_count}×{z_count} expected", items.len()));
    }
    let mut cells = Vec::with_capacity(items.len());
    for (n, c) in items.iter().enumerate() {
        let mut ids = Vec::new();
        for p in c.as_array().into_iter().flatten() {
            let h = o.handle(p).ok_or("cell item not a point")?;
            ids.push(*by_iid.get(&h).ok_or("cell point outside the zone's array")?);
        }
        let (x, z) = (n as i32 % x_count, n as i32 / x_count);
        let (move_points, cover_points) = if cover { (Vec::new(), ids) } else { (ids, Vec::new()) };
        cells.push(Cell { x, z, move_points, cover_points });
    }
    let (move_results, cover_results) = (vec![None; MAX_POINTS], vec![None; MAX_POINTS]);
    Ok(Some(Grid { cell_size: cell_size as i32, origin, x_count, z_count, cells, move_results, cover_results }))
}
