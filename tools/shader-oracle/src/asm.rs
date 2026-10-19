//! What a disassembly declares and reads: constant buffers (register counts), resources,
//! samplers, outputs, and every directly addressed `cbN[k]` register.

use std::collections::{BTreeMap, BTreeSet};

#[derive(Debug, Default, Clone)]
pub struct Asm {
    /// slot -> declared register count (`dcl_constantbuffer CB0[258]`).
    pub cbuffers: BTreeMap<u32, u32>,
    /// slot -> resource kind (`texture2d`, `texturecube`, ...).
    pub resources: BTreeMap<u32, String>,
    pub samplers: BTreeSet<u32>,
    /// `o` registers written (`dcl_output o0.xyzw`).
    pub outputs: BTreeSet<u32>,
    /// (slot, register) read with a literal index.
    pub reads: BTreeSet<(u32, u32)>,
    /// Slots also read through a dynamic index (`cb0[r1.x + 4]`).
    pub indexed: BTreeSet<u32>,
}

fn num(s: &str) -> Option<u32> {
    let d: String = s.chars().take_while(char::is_ascii_digit).collect();
    d.parse().ok()
}

pub fn parse(text: &str) -> Asm {
    let mut a = Asm::default();
    for line in text.lines().map(str::trim) {
        if let Some(rest) = line.strip_prefix("dcl_constantbuffer CB") {
            if let (Some(slot), Some(count)) =
                (num(rest), rest.split_once('[').and_then(|(_, c)| num(c)))
            {
                a.cbuffers.insert(slot, count);
            }
            continue;
        }
        if let Some(rest) = line.strip_prefix("dcl_resource_") {
            let kind = rest.split_whitespace().next().unwrap_or("").to_string();
            if let Some(slot) = rest.rsplit_once(" t").and_then(|(_, t)| num(t)) {
                a.resources.insert(slot, kind);
            }
            continue;
        }
        if let Some(rest) = line.strip_prefix("dcl_sampler s") {
            a.samplers.extend(num(rest));
            continue;
        }
        if let Some(rest) = line.strip_prefix("dcl_output o") {
            a.outputs.extend(num(rest));
            continue;
        }
        if line.starts_with("dcl_") || line.starts_with("//") {
            continue;
        }
        let mut s = line;
        while let Some(at) = s.find("cb") {
            s = &s[at + 2..];
            let Some(slot) = num(s) else { continue };
            let Some(open) = s.find('[') else { break };
            let inner = &s[open + 1..s[open..].find(']').map_or(s.len(), |e| open + e)];
            match num(inner) {
                Some(reg) if !inner.contains('r') => {
                    a.reads.insert((slot, reg));
                }
                _ => {
                    a.indexed.insert(slot);
                }
            }
        }
    }
    a
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn declarations_and_reads() {
        let t = "ps_5_0\n\
            dcl_constantbuffer CB0[258], immediateIndexed\n\
            dcl_constantbuffer CB3[4], dynamicIndexed\n\
            dcl_sampler s0, mode_default\n\
            dcl_resource_texture2d (float,float,float,float) t2\n\
            dcl_resource_texturecube (float,float,float,float) t5\n\
            dcl_output o0.xyzw\n\
            dcl_output o3.xyzw\n\
            mad r0.xy, v1.xyxx, cb0[22].xyxx, cb0[22].zwzz\n\
            mul r1.x, cb3[r0.w + 1].x, l(2.0)\n";
        let a = parse(t);
        assert_eq!(a.cbuffers.get(&0), Some(&258));
        assert_eq!(a.cbuffers.get(&3), Some(&4));
        assert!(a.samplers.contains(&0));
        assert_eq!(a.resources.get(&2).map(String::as_str), Some("texture2d"));
        assert_eq!(a.resources.get(&5).map(String::as_str), Some("texturecube"));
        assert_eq!(a.outputs.iter().copied().collect::<Vec<_>>(), vec![0, 3]);
        assert!(a.reads.contains(&(0, 22)));
        assert!(a.indexed.contains(&3));
    }
}
