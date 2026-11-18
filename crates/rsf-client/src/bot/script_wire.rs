//! `wire <out prefab> <out slot> <in prefab> <in slot>`: the wire tool's two clicks as a client
//! sends them — `WireTool.RPC_WireStarted` at the output slot, then `RPC_MakeConnection` from the
//! input (docs/net/REPRO.md § Scripts).

use rsf_net::Vector3;
use rsf_proto::Message;
use rsf_proto::generated::global::NetworkableId;
use rsf_proto::generated::protobuf::WireConnectionMessage;
use serde_json::json;

use super::agent::Bot;
use super::script_ent::{approach, missing, nearest};
use super::steps::v3;
use super::view::Near;
use crate::error::Result;

const WIRE_TOOL: i32 = -144_417_939;
const HOSE_TOOL: i32 = 363_163_265;
const PIPE_TOOL: i32 = -144_513_264;

/// The tool a `wire` / `hose` / `pipe` step wields.
pub fn tool(verb: &str) -> i32 {
    match verb {
        "hose" => HOSE_TOOL,
        "pipe" => PIPE_TOOL,
        _ => WIRE_TOOL,
    }
}
/// Surface ids, used when the surface lacks the names.
const RPC_WIRE_STARTED: u32 = 4_283_846_014;
const RPC_MAKE_CONNECTION: u32 = 2_571_821_359;

type Mat = [[f32; 3]; 3];

/// `Quaternion.Euler(e)` as a matrix: Ry · Rx · Rz (a deployable on a slope is tilted, and over a
/// few metres of wire the tilt moves the far end out of its 0.5 m bounds margin).
fn euler(e: &Vector3) -> Mat {
    let ((sx, cx), (sy, cy), (sz, cz)) = (e.x.to_radians().sin_cos(), e.y.to_radians().sin_cos(), e.z.to_radians().sin_cos());
    [
        [cy * cz + sy * sx * sz, -cy * sz + sy * sx * cz, sy * cx],
        [cx * sz, cx * cz, -sx],
        [-sy * cz + cy * sx * sz, sy * sz + cy * sx * cz, cy * cx],
    ]
}

/// The entity's rotation, position and bounds centre in world space (its origin without bounds).
fn pose(bot: &mut Bot, n: &Near) -> (Mat, Vector3, Vector3) {
    let own = bot.view().own_id;
    let rot = |bot: &mut Bot, id: u64| bot.client().ok().and_then(|c| c.cache.get(id)).map_or([[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]], |e| euler(&e.rot));
    let mut m = rot(bot, n.id);
    // a child's rotation is local to its parent's (a computer station's IO child)
    if n.parent != 0 && n.parent != own {
        let p = rot(bot, n.parent);
        m = std::array::from_fn(|r| std::array::from_fn(|c| (0..3).map(|k| p[r][k] * m[k][c]).sum()));
    }
    let c = bot.sh.truth.bounds.get(&n.prefab).map_or([0.0; 3], |b| [b.center.x, b.center.y, b.center.z]);
    let w = |r: usize| m[r][0] * c[0] + m[r][1] * c[1] + m[r][2] * c[2];
    let at = Vector3 { x: n.pos.x + w(0), y: n.pos.y + w(1), z: n.pos.z + w(2) };
    (m, n.pos.clone(), at)
}

/// `InverseTransformPoint` for a unit-scale transform.
fn local(m: &Mat, origin: &Vector3, p: &Vector3) -> Vector3 {
    let d = [p.x - origin.x, p.y - origin.y, p.z - origin.z];
    let l = |c: usize| m[0][c] * d[0] + m[1][c] * d[1] + m[2][c] * d[2];
    Vector3 { x: l(0), y: l(1), z: l(2) }
}

pub async fn wire(bot: &mut Bot, (out_short, out_slot): (&str, i32), (in_short, in_slot): (&str, i32), tool: i32) -> Result<()> {
    let Some(o) = nearest(bot, out_short) else { return missing(bot, "wire", out_short) };
    let Some(i) = nearest(bot, in_short) else { return missing(bot, "wire", in_short) };
    let Some(h) = bot.wield(tool, 1).await? else { return missing(bot, "wire", "the wire tool") };
    approach(bot, &o).await?;
    let mut args = o.id.to_le_bytes().to_vec();
    args.extend(out_slot.to_le_bytes());
    args.push(0);
    bot.rpc_named(("WireTool", "RPC_WireStarted", RPC_WIRE_STARTED), h.entity, args, json!([o.id, out_slot, false]), 400)
        .await?;
    approach(bot, &i).await?;
    // WireTool.ValidateLine: points in the output's space, the input end first, the output end last
    let ((om, op, oc), (_, _, ic)) = (pose(bot, &o), pose(bot, &i));
    let line_points = vec![v3(&local(&om, &op, &ic)), v3(&local(&om, &op, &oc))];
    let msg = WireConnectionMessage {
        input_id: NetworkableId(i.id),
        input_index: in_slot,
        output_id: NetworkableId(o.id),
        output_index: out_slot,
        slack_levels: vec![0.0; line_points.len()],
        line_points,
        ..WireConnectionMessage::default()
    };
    let shown = json!({"in": [i.id, in_slot], "out": [o.id, out_slot]});
    let bytes = msg.to_bytes().unwrap_or_default();
    bot.rpc_named(("WireTool", "RPC_MakeConnection", RPC_MAKE_CONNECTION), h.entity, bytes, shown, 1000).await?;
    bot.holster().await
}
