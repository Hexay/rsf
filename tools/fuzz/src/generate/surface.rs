//! Structure-aware RPCs from `data/surface/<build>/surface.json` (docs/design/BOTFARM.md): each
//! handler's statically extracted `msg.read.*` sequence, filled with valid-shaped values or
//! adversarial ones, sent to an entity of the handler's type (or, sometimes, of another).

use std::path::Path;

use rsf_net::{NetWriter, Payload, RpcMessage};
use serde::Deserialize;

use crate::rng::{FLOATS, INTS, Rng};
use crate::view::View;

#[derive(Debug, Clone, Deserialize)]
pub struct Arg {
    pub read: String,
    #[serde(default)]
    pub proto: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Rpc {
    #[serde(rename = "type")]
    pub ty: String,
    pub name: String,
    pub id: u32,
    #[serde(default)]
    pub args: Vec<Arg>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Command {
    pub name: String,
    /// `int`, `float`, `bool`, `string`, `player`, `ulong`, `vector3`, `entityid`, …
    #[serde(default)]
    pub args: Vec<String>,
}

#[derive(Debug, Clone, Deserialize, Default)]
pub struct Surface {
    #[serde(default)]
    pub rpcs: Vec<Rpc>,
    #[serde(default)]
    pub console: Vec<Command>,
}

impl Surface {
    /// An absent file is an empty surface (it is built by another piece of the botfarm).
    pub fn load(p: &Path) -> Result<Self, String> {
        if !p.exists() {
            return Ok(Self::default());
        }
        let s = std::fs::read_to_string(p).map_err(|e| format!("{}: {e}", p.display()))?;
        serde_json::from_str(&s).map_err(|e| format!("{}: {e}", p.display()))
    }

    /// `(packet, note)`, or `None` with no RPCs. `hot`: indices of RPCs our server handles
    /// (`handled.rs`), drawn most of the time.
    pub fn rpc(&self, rng: &mut Rng, view: &View, hot: &[usize]) -> Option<(Vec<u8>, String)> {
        let r = match rng.pick(hot) {
            Some(&i) if rng.chance(0.7) => self.rpcs.get(i)?,
            _ => rng.pick(&self.rpcs)?,
        };
        let right = view.by_type.get(&r.ty).filter(|v| !v.is_empty());
        let entity = match right {
            Some(v) if rng.chance(0.85) => *rng.pick(v)?,
            _ => *rng.pick(&view.entities)?,
        };
        let adversarial = rng.chance(0.5);
        encode(rng, view, r, entity, adversarial)
    }

    /// An RPC declared on a type of `entity`'s chain, aimed at it.
    pub fn rpc_on(&self, rng: &mut Rng, view: &View, entity: u64) -> Option<(Vec<u8>, String)> {
        let fits: Vec<&Rpc> = self
            .rpcs
            .iter()
            .filter(|r| view.by_type.get(&r.ty).is_some_and(|v| v.binary_search(&entity).is_ok()))
            .collect();
        let r = *rng.pick(&fits)?;
        let adversarial = rng.chance(0.5);
        encode(rng, view, r, entity, adversarial)
    }
}

/// `r`'s read sequence filled in; `adversarial` mixes edge values into half the args.
pub fn encode(rng: &mut Rng, view: &View, r: &Rpc, entity: u64, adversarial: bool) -> Option<(Vec<u8>, String)> {
    let mut w = NetWriter::new(rsf_net::MessageType::RPCMessage);
    for a in &r.args {
        let edge = adversarial && rng.chance(0.5);
        if a.proto.is_some() {
            w.raw(&proto_junk(rng, edge));
        } else {
            arg(&mut w, &a.read, rng, view, edge);
        }
    }
    let args = w.finish()[1..].to_vec();
    let p = RpcMessage { entity, name_id: r.id, args }.encode().ok()?;
    Some((p, format!("surface:{}.{}{}", r.ty, r.name, if adversarial { " adv" } else { "" })))
}

fn arg(w: &mut NetWriter, read: &str, rng: &mut Rng, view: &View, edge: bool) {
    let int = |rng: &mut Rng| *rng.pick(&INTS).unwrap_or(&0);
    let float = |rng: &mut Rng| if edge { *rng.pick(&FLOATS).unwrap_or(&f32::NAN) } else { rng.below(2000) as f32 / 100.0 - 10.0 };
    let id = |rng: &mut Rng, pool: &[u64]| if edge { int(rng) as u64 } else { rng.pick(pool).copied().unwrap_or(0) };
    match read.to_ascii_lowercase().as_str() {
        "bool" | "bit" => w.u8(if edge { rng.byte() } else { u8::from(rng.chance(0.5)) }),
        "uint8" | "int8" | "byte" => w.u8(rng.byte()),
        "uint16" | "int16" => w.u16(if edge { u16::MAX } else { rng.below(10) as u16 }),
        "uint32" | "int32" => w.i32(if edge { int(rng) as i32 } else { rng.below(64) as i32 }),
        "uint64" | "int64" => w.u64(if edge { int(rng) as u64 } else { rng.below(64) as u64 }),
        "entityid" => w.u64(id(rng, &view.entities)),
        "itemid" => w.u64(id(rng, &view.items)),
        "itemcontainerid" => w.u64(id(rng, &view.containers)),
        "float" => w.f32(float(rng)),
        "double" => w.f64(f64::from(float(rng))),
        "color32" => w.raw(&rng.bytes(4)),
        "vector3" | "color" | "quaternion" | "ray" => {
            let n = match read.to_ascii_lowercase().as_str() {
                "vector3" => 3,
                "ray" => 6,
                _ => 4,
            };
            for _ in 0..n {
                w.f32(float(rng));
            }
            w
        }
        "string" | "stringraw" | "stringmultiline" => {
            let s = if edge { "\u{0}".repeat(rng.range(0, 70_000)) } else { "fuzz".to_owned() };
            w.string(&s)
        }
        "byteswithsize" | "temporarybyteswithsize" | "bytes" => {
            let n = if edge { rng.range(0, 200_000) } else { rng.below(32) };
            w.bytes_with_size(&rng.bytes(n))
        }
        _ => w.raw(&rng.bytes(4)),
    };
}

/// Field 1..20 tags of every wire type with random payloads; empty is the valid default.
fn proto_junk(rng: &mut Rng, adversarial: bool) -> Vec<u8> {
    let mut out = Vec::new();
    if !adversarial && rng.chance(0.5) {
        return out;
    }
    for _ in 0..rng.range(1, 8) {
        let field = rng.range(1, 20) as u8;
        match rng.below(3) {
            0 => {
                out.push(field << 3);
                out.extend(std::iter::repeat_n(0xFF, rng.below(10)));
                out.push(0x01);
            }
            1 => {
                out.push(field << 3 | 5);
                out.extend(f32::NAN.to_le_bytes());
            }
            _ => {
                let n = rng.below(40);
                out.push(field << 3 | 2);
                out.push(if adversarial { 0x7F } else { n as u8 });
                out.extend(rng.bytes(n));
            }
        }
    }
    out
}
