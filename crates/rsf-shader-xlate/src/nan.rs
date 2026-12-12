//! NaN float constants out of the constant section. vkd3d keeps integer immediates (masks such
//! as 0xffffffff) in float-typed constants; WGSL forbids NaN constants and const-evaluated
//! bitcasts to NaN, so each one becomes a private `u32` loaded and bitcast at function entry,
//! and every constant composite built on one is constructed there too.

use std::collections::{BTreeMap, BTreeSet};

const HEADER: usize = 5;
const OP_EXT_INST: u32 = 12;
const OP_TYPE_INT: u32 = 21;
const OP_TYPE_FLOAT: u32 = 22;
const OP_TYPE_POINTER: u32 = 32;
const OP_CONSTANT: u32 = 43;
const OP_CONSTANT_COMPOSITE: u32 = 44;
const OP_FUNCTION: u32 = 54;
const OP_FUNCTION_END: u32 = 56;
const OP_VARIABLE: u32 = 59;
const OP_LOAD: u32 = 61;
const OP_STORE: u32 = 62;
const OP_VECTOR_SHUFFLE: u32 = 79;
const OP_COMPOSITE_CONSTRUCT: u32 = 80;
const OP_COMPOSITE_EXTRACT: u32 = 81;
const OP_COMPOSITE_INSERT: u32 = 82;
const OP_BITCAST: u32 = 124;
const OP_LOOP_MERGE: u32 = 246;
const OP_SELECTION_MERGE: u32 = 247;
const OP_LABEL: u32 = 248;
const OP_BRANCH_CONDITIONAL: u32 = 250;
const OP_SWITCH: u32 = 251;
const OP_LINE: u32 = 8;
const STORAGE_PRIVATE: u32 = 6;

fn inst(op: u32, operands: &[u32]) -> Vec<u32> {
    let mut v = vec![((operands.len() as u32 + 1) << 16) | op];
    v.extend(operands);
    v
}

/// Word indices of `x` that are value ids a constant may be used through.
fn value_operands(x: &[u32]) -> std::ops::Range<usize> {
    let n = x.len();
    match x[0] & 0xffff {
        OP_LINE | OP_LOOP_MERGE | OP_SELECTION_MERGE | OP_LABEL | OP_VARIABLE => 0..0,
        OP_EXT_INST => 5..n,
        OP_COMPOSITE_EXTRACT | OP_LOAD => 3..4.min(n),
        OP_COMPOSITE_INSERT | OP_VECTOR_SHUFFLE => 3..5.min(n),
        OP_STORE => 1..3.min(n),
        OP_SWITCH | OP_BRANCH_CONDITIONAL => 1..2.min(n),
        // Gotcha: image instructions carry a literal mask among their ids (`image_mask_at`).
        _ => 1..n,
    }
}

/// Position of the image-operands mask word, for the opcodes that take one.
fn image_mask_at(op: u32) -> Option<usize> {
    match op {
        87 | 88 | 91 | 92 | 95 | 98 => Some(5),
        89 | 90 | 93 | 94 | 96 | 97 => Some(6),
        99 => Some(4),
        _ => None,
    }
}

fn is_nan_bits(bits: u32) -> bool {
    f32::from_bits(bits).is_nan()
}

/// Rewrites `w` so no float constant is NaN; returns it unchanged when none is.
pub fn hoist(w: &[u32]) -> Vec<u32> {
    let mut insts: Vec<&[u32]> = Vec::new();
    let mut i = HEADER;
    while i < w.len() {
        let len = (w[i] >> 16) as usize;
        if len == 0 || i + len > w.len() {
            return w.to_vec();
        }
        insts.push(&w[i..i + len]);
        i += len;
    }
    let op = |x: &[u32]| x[0] & 0xffff;
    let float32: BTreeSet<u32> =
        insts.iter().filter(|x| op(x) == OP_TYPE_FLOAT && x[2] == 32).map(|x| x[1]).collect();
    // id -> (type, NaN bits) and id -> (type, constituents) of everything to rebuild per function.
    let mut nans: BTreeMap<u32, (u32, u32)> = BTreeMap::new();
    let mut composites: Vec<(u32, u32, Vec<u32>)> = Vec::new();
    for x in &insts {
        if op(x) == OP_CONSTANT && x.len() == 4 && float32.contains(&x[1]) && is_nan_bits(x[3]) {
            nans.insert(x[2], (x[1], x[3]));
        } else if op(x) == OP_CONSTANT_COMPOSITE
            && x[3..].iter().any(|c| nans.contains_key(c) || composites.iter().any(|k| k.0 == *c))
        {
            composites.push((x[2], x[1], x[3..].to_vec()));
        }
    }
    if nans.is_empty() {
        return w.to_vec();
    }
    let tainted = |id: &u32| nans.contains_key(id) || composites.iter().any(|k| k.0 == *id);
    let mut bound = w[3];
    let mut fresh = || {
        bound += 1;
        bound - 1
    };
    let uint = insts.iter().find(|x| op(x) == OP_TYPE_INT && x[2] == 32 && x[3] == 0).map(|x| x[1]);
    let mut globals: Vec<Vec<u32>> = Vec::new();
    let uint = uint.unwrap_or_else(|| {
        let id = fresh();
        globals.push(inst(OP_TYPE_INT, &[id, 32, 0]));
        id
    });
    let ptr = fresh();
    globals.push(inst(OP_TYPE_POINTER, &[ptr, STORAGE_PRIVATE, uint]));
    // NaN id -> private variable holding its bits.
    let mut vars: BTreeMap<u32, u32> = BTreeMap::new();
    for (&id, &(_, bits)) in &nans {
        let (c, v) = (fresh(), fresh());
        globals.push(inst(OP_CONSTANT, &[uint, c, bits]));
        globals.push(inst(OP_VARIABLE, &[ptr, v, STORAGE_PRIVATE, c]));
        vars.insert(id, v);
    }

    let mut out: Vec<u32> = w[..HEADER].to_vec();
    let mut k = 0;
    let mut placed_globals = false;
    while k < insts.len() {
        let x = insts[k];
        match op(x) {
            OP_CONSTANT if nans.contains_key(&x[2]) => {}
            OP_CONSTANT_COMPOSITE if tainted(&x[2]) => {}
            OP_FUNCTION => {
                if !placed_globals {
                    out.extend(globals.iter().flatten());
                    placed_globals = true;
                }
                let end = (k..insts.len()).find(|&j| op(insts[j]) == OP_FUNCTION_END).unwrap_or(insts.len() - 1);
                let body = &insts[k..=end];
                let used: BTreeSet<u32> = body
                    .iter()
                    .flat_map(|y| y[value_operands(y)].iter().copied())
                    .filter(tainted)
                    .collect();
                // Everything a used composite needs, in definition order.
                let mut need = used.clone();
                for (id, _, parts) in composites.iter().rev() {
                    if need.contains(id) {
                        need.extend(parts.iter().copied().filter(tainted));
                    }
                }
                let mut map: BTreeMap<u32, u32> = BTreeMap::new();
                let mut prologue: Vec<Vec<u32>> = Vec::new();
                for (&id, &(ty, _)) in nans.iter().filter(|(id, _)| need.contains(id)) {
                    let (l, f) = (fresh(), fresh());
                    prologue.push(inst(OP_LOAD, &[uint, l, vars[&id]]));
                    prologue.push(inst(OP_BITCAST, &[ty, f, l]));
                    map.insert(id, f);
                }
                for (id, ty, parts) in composites.iter().filter(|c| need.contains(&c.0)) {
                    let r = fresh();
                    let mut ops = vec![*ty, r];
                    ops.extend(parts.iter().map(|p| *map.get(p).unwrap_or(p)));
                    prologue.push(inst(OP_COMPOSITE_CONSTRUCT, &ops));
                    map.insert(*id, r);
                }
                // After the entry block's label and its OpVariables.
                let label = body.iter().position(|y| op(y) == OP_LABEL).unwrap_or(0);
                let at = (label + 1..body.len()).find(|&j| op(body[j]) != OP_VARIABLE).unwrap_or(body.len());
                for (j, y) in body.iter().enumerate() {
                    if j == at {
                        out.extend(prologue.iter().flatten());
                    }
                    let mask = image_mask_at(op(y));
                    let range = value_operands(y);
                    out.extend(y.iter().enumerate().map(|(n, word)| {
                        if range.contains(&n) && Some(n) != mask {
                            *map.get(word).unwrap_or(word)
                        } else {
                            *word
                        }
                    }));
                }
                k = end;
            }
            _ => out.extend(x),
        }
        k += 1;
    }
    out[3] = bound;
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const NAN: u32 = 0xffff_ffff;

    #[test]
    fn nan_constant_and_its_composite_move_into_the_function() {
        let mut w = vec![0x0723_0203, 0x0001_0000, 0, 50, 0];
        for x in [
            inst(OP_TYPE_FLOAT, &[1, 32]),
            inst(OP_TYPE_INT, &[2, 32, 0]),
            inst(23, &[3, 1, 2]),
            inst(OP_CONSTANT, &[1, 10, NAN]),
            inst(OP_CONSTANT, &[1, 11, 1.0f32.to_bits()]),
            inst(OP_CONSTANT_COMPOSITE, &[3, 12, 10, 11]),
            inst(OP_FUNCTION, &[20, 30, 0, 21]),
            inst(OP_LABEL, &[31]),
            inst(OP_COMPOSITE_EXTRACT, &[1, 32, 12, 10]),
            inst(OP_EXT_INST, &[1, 33, 40, 10, 10]),
            inst(253, &[]),
            inst(OP_FUNCTION_END, &[]),
        ] {
            w.extend(x);
        }
        let out = hoist(&w);
        let mut ops = Vec::new();
        let mut i = HEADER;
        while i < out.len() {
            let len = (out[i] >> 16) as usize;
            ops.push((out[i] & 0xffff, out[i + 1..i + len].to_vec()));
            i += len;
        }
        // ptr 50, bits const 51, var 52, load 53, cast 54, construct 55.
        assert_eq!(out[3], 56);
        assert!(!ops.iter().any(|(o, a)| *o == OP_CONSTANT && a[1] == 10));
        assert!(!ops.iter().any(|(o, _)| *o == OP_CONSTANT_COMPOSITE));
        assert!(ops.contains(&(OP_CONSTANT, vec![2, 51, NAN])));
        assert!(ops.contains(&(OP_VARIABLE, vec![50, 52, STORAGE_PRIVATE, 51])));
        let label = ops.iter().position(|(o, _)| *o == OP_LABEL).unwrap_or(0);
        assert_eq!(ops[label + 1], (OP_LOAD, vec![2, 53, 52]));
        assert_eq!(ops[label + 2], (OP_BITCAST, vec![1, 54, 53]));
        assert_eq!(ops[label + 3], (OP_COMPOSITE_CONSTRUCT, vec![3, 55, 54, 11]));
        // The extract index 10 is a literal and stays; the ext-inst number 10 stays, its operand moves.
        assert_eq!(ops[label + 4], (OP_COMPOSITE_EXTRACT, vec![1, 32, 55, 10]));
        assert_eq!(ops[label + 5], (OP_EXT_INST, vec![1, 33, 40, 10, 54]));
    }

    #[test]
    fn modules_without_nan_constants_are_untouched() {
        let mut w = vec![0x0723_0203, 0x0001_0000, 0, 50, 0];
        w.extend(inst(OP_TYPE_FLOAT, &[1, 32]));
        w.extend(inst(OP_CONSTANT, &[1, 10, 2.0f32.to_bits()]));
        assert_eq!(hoist(&w), w);
    }
}
