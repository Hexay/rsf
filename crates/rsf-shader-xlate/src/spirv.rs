//! SPIR-V word patches on vkd3d's output: what naga's front end and WGSL cannot take
//! ([`legalize`], [`demote_point_size`]) and binding numbers by D3D register ([`rebind`]).
//! Every patch and the blobs it bites: research/client/exp-dxbc-translate.md § naga.

use std::collections::{BTreeSet, HashMap};

const HEADER: usize = 5;
const OP_NAME: u32 = 5;
const OP_EXTENSION: u32 = 10;
const OP_ENTRY_POINT: u32 = 15;
const OP_CAPABILITY: u32 = 17;
const OP_TYPE_IMAGE: u32 = 25;
const OP_TYPE_POINTER: u32 = 32;
const OP_CONSTANT_NULL: u32 = 46;
const OP_VARIABLE: u32 = 59;
const OP_DECORATE: u32 = 71;
const DECORATION_BUILTIN: u32 = 11;
const DECORATION_LOCATION: u32 = 30;
const DECORATION_BINDING: u32 = 33;
const DECORATION_DESCRIPTOR_SET: u32 = 34;
const BUILTIN_POINT_SIZE: u32 = 1;
const BUILTIN_BASE_VERTEX: u32 = 4424;
const BUILTIN_DRAW_INDEX: u32 = 4426;
const CAP_DRAW_PARAMETERS: u32 = 4427;
const STORAGE_PRIVATE: u32 = 6;
const DIM_1D: u32 = 0;
const DIM_BUFFER: u32 = 5;

pub fn words(bytes: &[u8]) -> Vec<u32> {
    bytes.as_chunks::<4>().0.iter().map(|b| u32::from_le_bytes(*b)).collect()
}

pub fn bytes(words: &[u32]) -> Vec<u8> {
    words.iter().flat_map(|w| w.to_le_bytes()).collect()
}

/// `(offset, opcode, word count)` of every instruction; stops at a malformed one.
pub(crate) fn instructions(w: &[u32]) -> impl Iterator<Item = (usize, u32, usize)> + '_ {
    let mut i = HEADER;
    std::iter::from_fn(move || {
        let head = *w.get(i)?;
        let len = (head >> 16) as usize;
        if len == 0 || i + len > w.len() {
            return None;
        }
        let at = i;
        i += len;
        Some((at, head & 0xffff, len))
    })
}

fn literal_string(w: &[u32]) -> String {
    let bytes: Vec<u8> = w.iter().flat_map(|v| v.to_le_bytes()).take_while(|b| *b != 0).collect();
    String::from_utf8_lossy(&bytes).into_owned()
}

/// vkd3d writes `gl_PointSize` from every vertex shader; WGSL has no such builtin. The decoration
/// becomes an unused inter-stage location (same word count).
pub fn demote_point_size(w: &mut [u32]) {
    let mut used = BTreeSet::new();
    let mut hit = None;
    for (i, op, len) in instructions(w) {
        if op == OP_DECORATE && len == 4 {
            if w[i + 2] == DECORATION_LOCATION {
                used.insert(w[i + 3]);
            } else if w[i + 2] == DECORATION_BUILTIN && w[i + 3] == BUILTIN_POINT_SIZE {
                hit = Some(i);
            }
        }
    }
    if let Some(i) = hit {
        w[i + 2] = DECORATION_LOCATION;
        w[i + 3] = (0..).find(|l| !used.contains(l)).unwrap_or(0);
    }
}

/// 1. `SV_VertexID`/`SV_InstanceID` come out as index - base (SPV_KHR_shader_draw_parameters,
///    which naga rejects): the base becomes a zero-initialised private, so draws must use base 0.
/// 2. Buffer SRVs come out as texel buffers, which WebGPU lacks: retyped as 1D textures.
pub fn legalize(w: &[u32]) -> Vec<u32> {
    let params: Vec<u32> = instructions(w)
        .filter(|&(i, op, len)| {
            op == OP_DECORATE
                && len == 4
                && w[i + 2] == DECORATION_BUILTIN
                && (BUILTIN_BASE_VERTEX..=BUILTIN_DRAW_INDEX).contains(&w[i + 3])
        })
        .map(|(i, _, _)| w[i + 1])
        .collect();
    let pointee = |ptr_ty: u32| {
        instructions(w)
            .find(|&(i, op, _)| op == OP_TYPE_POINTER && w[i + 1] == ptr_ty)
            .map(|(i, _, _)| w[i + 3])
    };
    let mut bound = w[3];
    let mut out = w[..HEADER].to_vec();
    for (i, op, len) in instructions(w) {
        let x = &w[i..i + len];
        match op {
            OP_CAPABILITY if x[1] == CAP_DRAW_PARAMETERS => {}
            OP_EXTENSION if literal_string(&x[1..]).starts_with("SPV_KHR_shader_draw_parameters") => {}
            OP_DECORATE if params.contains(&x[1]) => {}
            OP_ENTRY_POINT => {
                // words: op, model, id, name..., interface ids
                let name_end = (3..len).find(|&k| x[k].to_le_bytes().contains(&0)).unwrap_or(len - 1);
                let mut y = x[..=name_end].to_vec();
                y.extend(x[name_end + 1..].iter().filter(|id| !params.contains(id)));
                y[0] = ((y.len() as u32) << 16) | OP_ENTRY_POINT;
                out.extend(y);
            }
            OP_VARIABLE if params.contains(&x[2]) => match pointee(x[1]) {
                Some(p) => {
                    out.extend([(4 << 16) | OP_TYPE_POINTER, bound, STORAGE_PRIVATE, p]);
                    out.extend([(3 << 16) | OP_CONSTANT_NULL, p, bound + 1]);
                    out.extend([(5 << 16) | OP_VARIABLE, bound, x[2], STORAGE_PRIVATE, bound + 1]);
                    bound += 2;
                }
                None => out.extend(x),
            },
            OP_TYPE_IMAGE if x[3] == DIM_BUFFER => {
                out.extend(x);
                let at = out.len() - len;
                out[at + 3] = DIM_1D;
            }
            _ => out.extend(x),
        }
    }
    out[3] = bound;
    out
}

/// `OpName` of every id.
pub fn names(w: &[u32]) -> HashMap<u32, String> {
    instructions(w)
        .filter(|&(_, op, _)| op == OP_NAME)
        .map(|(i, _, len)| (w[i + 1], literal_string(&w[i + 2..i + len])))
        .collect()
}

/// Sets descriptor set `group` and the binding `binding(name)` gives on every named resource.
pub fn rebind(w: &mut [u32], group: u32, binding: impl Fn(&str) -> Option<u32>) {
    let names = names(w);
    let sites: Vec<(usize, u32)> = instructions(w)
        .filter(|&(_, op, len)| op == OP_DECORATE && len == 4)
        .filter_map(|(i, _, _)| {
            let b = names.get(&w[i + 1]).and_then(|n| binding(n))?;
            match w[i + 2] {
                DECORATION_DESCRIPTOR_SET => Some((i, group)),
                DECORATION_BINDING => Some((i, b)),
                _ => None,
            }
        })
        .collect();
    for (i, v) in sites {
        w[i + 3] = v;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn inst(op: u32, operands: &[u32]) -> Vec<u32> {
        let mut v = vec![((operands.len() as u32 + 1) << 16) | op];
        v.extend(operands);
        v
    }

    fn module(body: &[Vec<u32>]) -> Vec<u32> {
        let mut w = vec![0x0723_0203, 0x0001_0300, 0, 100, 0];
        w.extend(body.iter().flatten());
        w
    }

    #[test]
    fn point_size_takes_the_first_free_location() {
        let mut w = module(&[
            inst(OP_DECORATE, &[7, DECORATION_LOCATION, 0]),
            inst(OP_DECORATE, &[8, DECORATION_BUILTIN, BUILTIN_POINT_SIZE]),
        ]);
        demote_point_size(&mut w);
        assert_eq!(&w[9..13], &inst(OP_DECORATE, &[8, DECORATION_LOCATION, 1])[..]);
    }

    #[test]
    fn draw_parameters_become_a_private_and_buffers_1d() {
        let name = u32::from_le_bytes(*b"mai\0");
        let w = module(&[
            inst(OP_CAPABILITY, &[CAP_DRAW_PARAMETERS]),
            inst(OP_ENTRY_POINT, &[0, 4, name, 9, 10]),
            inst(OP_DECORATE, &[9, DECORATION_BUILTIN, BUILTIN_BASE_VERTEX]),
            inst(OP_TYPE_POINTER, &[20, 1, 21]),
            inst(OP_VARIABLE, &[20, 9, 1]),
            inst(OP_TYPE_IMAGE, &[30, 31, DIM_BUFFER, 0, 0, 0, 1, 0]),
        ]);
        let out = legalize(&w);
        let ops: Vec<(u32, Vec<u32>)> =
            instructions(&out).map(|(i, op, len)| (op, out[i + 1..i + len].to_vec())).collect();
        assert_eq!(out[3], 102);
        assert_eq!(ops[0], (OP_ENTRY_POINT, vec![0, 4, name, 10]));
        assert_eq!(ops[2], (OP_TYPE_POINTER, vec![100, STORAGE_PRIVATE, 21]));
        assert_eq!(ops[3], (OP_CONSTANT_NULL, vec![21, 101]));
        assert_eq!(ops[4], (OP_VARIABLE, vec![100, 9, STORAGE_PRIVATE, 101]));
        assert_eq!(ops[5].1[2], DIM_1D);
    }

    #[test]
    fn rebind_follows_names() {
        let name = u32::from_le_bytes(*b"t5\0\0");
        let mut w = module(&[
            inst(OP_NAME, &[4, name]),
            inst(OP_DECORATE, &[4, DECORATION_DESCRIPTOR_SET, 0]),
            inst(OP_DECORATE, &[4, DECORATION_BINDING, 2]),
        ]);
        rebind(&mut w, 1, |n| (n == "t5").then_some(105));
        assert_eq!((w[11], w[15]), (1, 105));
    }
}
