//! A pass stage's `m_CommonParameters` as text: constant buffers with each vector/matrix's byte
//! offset (so `cb<slot>[offset/16]` in a disassembly can be named), textures and samplers. Unity
//! strips DXBC reflection (no RDEF), so this table is where the names live. Per-variant extras
//! (`m_ParameterBlobIndices`) are not decoded.

use rsf_assets::object::Value;
use std::collections::BTreeMap;
use std::fmt::Write as _;

fn int(v: &Value<'_>, k: &str) -> i64 {
    v.get(k).and_then(Value::as_i64).unwrap_or(-1)
}

fn list<'v, 'a>(v: Option<&'v Value<'a>>) -> &'v [Value<'a>] {
    v.and_then(Value::as_array).unwrap_or_default()
}

/// `m_NameIndices` inverted: index -> name.
pub fn name_table(pass: &Value<'_>) -> BTreeMap<i64, String> {
    match pass.get("m_NameIndices") {
        Some(Value::Map(m)) => m
            .iter()
            .filter_map(|(k, v)| Some((v.as_i64()?, k.clone())))
            .collect(),
        _ => BTreeMap::new(),
    }
}

pub fn describe(common: &Value<'_>, names: &BTreeMap<i64, String>) -> String {
    let name = |i: i64| names.get(&i).cloned().unwrap_or_else(|| format!("#{i}"));
    let mut s = String::new();
    let bindings: BTreeMap<i64, i64> = list(common.get("m_ConstantBufferBindings"))
        .iter()
        .map(|b| (int(b, "m_NameIndex"), int(b, "m_Index")))
        .collect();
    for cb in list(common.get("m_ConstantBuffers")) {
        let n = int(cb, "m_NameIndex");
        let slot = bindings.get(&n).copied().unwrap_or(-1);
        let _ = writeln!(
            s,
            "cbuffer {} (cb{slot}, {} bytes)",
            name(n),
            int(cb, "m_Size")
        );
        let mut rows: Vec<(i64, String)> = Vec::new();
        for v in list(cb.get("m_VectorParams")) {
            let arr = int(v, "m_ArraySize");
            let arr = if arr > 0 {
                format!("[{arr}]")
            } else {
                String::new()
            };
            rows.push((
                int(v, "m_Index"),
                format!(
                    "{}{arr} float{}",
                    name(int(v, "m_NameIndex")),
                    int(v, "m_Dim")
                ),
            ));
        }
        for m in list(cb.get("m_MatrixParams")) {
            let arr = int(m, "m_ArraySize");
            let arr = if arr > 0 {
                format!("[{arr}]")
            } else {
                String::new()
            };
            rows.push((
                int(m, "m_Index"),
                format!(
                    "{}{arr} float4x{}",
                    name(int(m, "m_NameIndex")),
                    int(m, "m_RowCount")
                ),
            ));
        }
        rows.sort();
        for (off, what) in rows {
            let _ = writeln!(s, "  +{off:<5} cb{slot}[{}]  {what}", off / 16);
        }
    }
    for t in list(common.get("m_TextureParams")) {
        let _ = writeln!(
            s,
            "texture t{} {} (dim {})",
            int(t, "m_Index"),
            name(int(t, "m_NameIndex")),
            int(t, "m_Dim")
        );
    }
    for smp in list(common.get("m_Samplers")) {
        let _ = writeln!(
            s,
            "sampler s{} {}",
            int(smp, "bindPoint"),
            name(int(smp, "sampler"))
        );
    }
    s
}
