//! A vertex stage that reads chosen inputs with z negated: fed a mesh mirrored along z, it
//! computes on the un-mirrored one. A word patch on vkd3d's output, before either route.

use crate::spirv::instructions;
use std::collections::{HashMap, HashSet};

const OP_TYPE_FLOAT: u32 = 22;
const OP_TYPE_VECTOR: u32 = 23;
const OP_TYPE_POINTER: u32 = 32;
const OP_CONSTANT: u32 = 43;
const OP_CONSTANT_COMPOSITE: u32 = 44;
const OP_FUNCTION: u32 = 54;
const OP_FUNCTION_CALL: u32 = 57;
const OP_VARIABLE: u32 = 59;
const OP_LOAD: u32 = 61;
const OP_STORE: u32 = 62;
const OP_COPY_MEMORY: u32 = 63;
const OP_ACCESS_CHAIN: u32 = 65;
const OP_IN_BOUNDS_ACCESS_CHAIN: u32 = 66;
const OP_DECORATE: u32 = 71;
const OP_COPY_OBJECT: u32 = 83;
const OP_F_NEGATE: u32 = 127;
const OP_F_MUL: u32 = 133;
const DECORATION_LOCATION: u32 = 30;
const STORAGE_INPUT: u32 = 1;
const HEADER: usize = 5;

fn inst(op: u32, operands: &[u32]) -> Vec<u32> {
    let mut v = vec![((operands.len() as u32 + 1) << 16) | op];
    v.extend(operands);
    v
}

/// `w` with every read of the float-vector inputs at `locations` negated in z. Err: an input is
/// used in a way this patch does not follow.
pub fn negate_z(w: &[u32], locations: &[u32]) -> Result<Vec<u32>, String> {
    let find = |op: u32, id_at: usize, id: u32| instructions(w).find(|&(i, o, len)| o == op && len > id_at && w[i + id_at] == id).map(|(i, _, _)| i);
    let located: HashSet<u32> = instructions(w)
        .filter(|&(i, op, len)| op == OP_DECORATE && len == 4 && w[i + 2] == DECORATION_LOCATION && locations.contains(&w[i + 3]))
        .map(|(i, _, _)| w[i + 1])
        .collect();
    // Input variable -> (vector type, component count), for float vectors that have a z.
    let mut inputs: HashMap<u32, (u32, u32)> = HashMap::new();
    let mut float = None;
    for (i, op, len) in instructions(w) {
        if op != OP_VARIABLE || len < 4 || w[i + 3] != STORAGE_INPUT || !located.contains(&w[i + 2]) {
            continue;
        }
        let vector = find(OP_TYPE_POINTER, 1, w[i + 1]).map(|p| w[p + 3]).and_then(|t| find(OP_TYPE_VECTOR, 1, t));
        let Some(v) = vector.filter(|&v| w[v + 3] >= 3 && find(OP_TYPE_FLOAT, 1, w[v + 2]).is_some()) else {
            continue;
        };
        float = Some(w[v + 2]);
        inputs.insert(w[i + 2], (w[v + 1], w[v + 3]));
    }
    let Some(float) = float else {
        return Ok(w.to_vec());
    };
    let mut bound = w[3];
    let mut fresh = || {
        bound += 1;
        bound - 1
    };
    let (one, minus) = (fresh(), fresh());
    let mut globals = vec![inst(OP_CONSTANT, &[float, one, 1f32.to_bits()]), inst(OP_CONSTANT, &[float, minus, (-1f32).to_bits()])];
    let mut factors: HashMap<u32, u32> = HashMap::new();
    for &(ty, n) in inputs.values() {
        factors.entry(ty).or_insert_with(|| {
            let id = fresh();
            let mut ops = vec![ty, id, one, one, minus];
            ops.extend((3..n).map(|_| one));
            globals.push(inst(OP_CONSTANT_COMPOSITE, &ops));
            id
        });
    }
    let constant = |id: u32| find(OP_CONSTANT, 2, id).map(|c| w[c + 3]);
    let mut z_pointers = HashSet::new();
    let mut out = w[..HEADER].to_vec();
    let mut in_functions = false;
    for (i, op, len) in instructions(w) {
        let x = &w[i..i + len];
        if op == OP_FUNCTION && !in_functions {
            in_functions = true;
            out.extend(globals.iter().flatten());
        }
        match op {
            OP_LOAD if inputs.contains_key(&x[3]) => {
                let tmp = fresh();
                out.extend(inst(OP_LOAD, &[x[1], tmp, x[3]]));
                out.extend(inst(OP_F_MUL, &[x[1], x[2], tmp, factors[&inputs[&x[3]].0]]));
            }
            OP_LOAD if z_pointers.contains(&x[3]) => {
                let tmp = fresh();
                out.extend(inst(OP_LOAD, &[x[1], tmp, x[3]]));
                out.extend(inst(OP_F_NEGATE, &[x[1], x[2], tmp]));
            }
            OP_ACCESS_CHAIN | OP_IN_BOUNDS_ACCESS_CHAIN if inputs.contains_key(&x[3]) => {
                match (len, x.get(4).and_then(|id| constant(*id))) {
                    (5, Some(2)) => _ = z_pointers.insert(x[2]),
                    (5, Some(_)) => {}
                    _ => return Err("a mirrored input is indexed by a non-constant".into()),
                }
                out.extend(x);
            }
            OP_COPY_MEMORY if inputs.contains_key(&x[2]) => {
                let (ty, _) = inputs[&x[2]];
                let (copied, scaled) = (fresh(), fresh());
                out.extend(x);
                out.extend(inst(OP_LOAD, &[ty, copied, x[1]]));
                out.extend(inst(OP_F_MUL, &[ty, scaled, copied, factors[&ty]]));
                out.extend(inst(OP_STORE, &[x[1], scaled]));
            }
            OP_FUNCTION_CALL | OP_COPY_MEMORY | OP_COPY_OBJECT if in_functions && x[1..].iter().any(|id| inputs.contains_key(id)) => {
                return Err(format!("a mirrored input is read by opcode {op}"));
            }
            _ => out.extend(x),
        }
    }
    out[3] = bound;
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn module(body: &[Vec<u32>]) -> Vec<u32> {
        let mut w = vec![0x0723_0203, 0x0001_0300, 0, 100, 0];
        w.extend(body.iter().flatten());
        w
    }

    fn ops(w: &[u32]) -> Vec<(u32, Vec<u32>)> {
        instructions(w).map(|(i, op, len)| (op, w[i + 1..i + len].to_vec())).collect()
    }

    /// float 1, vec4 2, ptr 3, input 4 at location 0; int 5, constant 6 = 2, float ptr 7.
    fn head() -> Vec<Vec<u32>> {
        vec![
            inst(OP_DECORATE, &[4, DECORATION_LOCATION, 0]),
            inst(OP_TYPE_FLOAT, &[1, 32]),
            inst(OP_TYPE_VECTOR, &[2, 1, 4]),
            inst(OP_TYPE_POINTER, &[3, STORAGE_INPUT, 2]),
            inst(OP_VARIABLE, &[3, 4, STORAGE_INPUT]),
            inst(OP_CONSTANT, &[5, 6, 2]),
            inst(OP_TYPE_POINTER, &[7, STORAGE_INPUT, 1]),
        ]
    }

    #[test]
    fn whole_loads_are_scaled_and_z_loads_negated() {
        let mut body = head();
        body.extend([
            inst(OP_FUNCTION, &[9, 10, 0, 11]),
            inst(OP_LOAD, &[2, 20, 4]),
            inst(OP_ACCESS_CHAIN, &[7, 21, 4, 6]),
            inst(OP_LOAD, &[1, 22, 21]),
        ]);
        let out = negate_z(&module(&body), &[0]).unwrap_or_default();
        let o = ops(&out);
        assert_eq!(out[3], 105);
        assert_eq!(o[7], (OP_CONSTANT, vec![1, 100, 1f32.to_bits()]));
        assert_eq!(o[9], (OP_CONSTANT_COMPOSITE, vec![2, 102, 100, 100, 101, 100]));
        assert_eq!(o[11], (OP_LOAD, vec![2, 103, 4]));
        assert_eq!(o[12], (OP_F_MUL, vec![2, 20, 103, 102]));
        assert_eq!(o[14], (OP_LOAD, vec![1, 104, 21]));
        assert_eq!(o[15], (OP_F_NEGATE, vec![1, 22, 104]));
    }

    #[test]
    fn a_copy_is_scaled_where_it_lands() {
        let mut body = head();
        body.extend([inst(OP_FUNCTION, &[9, 10, 0, 11]), inst(OP_COPY_MEMORY, &[30, 4])]);
        let out = negate_z(&module(&body), &[0]).unwrap_or_default();
        let o = ops(&out);
        assert_eq!(o[11], (OP_COPY_MEMORY, vec![30, 4]));
        assert_eq!(o[12], (OP_LOAD, vec![2, 103, 30]));
        assert_eq!(o[13], (OP_F_MUL, vec![2, 104, 103, 102]));
        assert_eq!(o[14], (OP_STORE, vec![30, 104]));
    }

    #[test]
    fn other_locations_and_outputs_are_left_alone() {
        let mut body = head();
        body.extend([inst(OP_FUNCTION, &[9, 10, 0, 11]), inst(OP_LOAD, &[2, 20, 4])]);
        let w = module(&body);
        assert_eq!(negate_z(&w, &[3]), Ok(w.clone()));
        let mut output = head();
        output[4] = inst(OP_VARIABLE, &[3, 4, 3]);
        let w = module(&output);
        assert_eq!(negate_z(&w, &[0]), Ok(w.clone()));
    }

    #[test]
    fn an_unfollowed_use_is_an_error() {
        let mut body = head();
        body.extend([inst(OP_FUNCTION, &[9, 10, 0, 11]), inst(OP_COPY_OBJECT, &[3, 20, 4])]);
        assert!(negate_z(&module(&body), &[0]).is_err());
    }
}
