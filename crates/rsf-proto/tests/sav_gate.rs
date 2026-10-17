//! Acceptance gate: every entity in a `.sav` written by the schema's build decodes and re-encodes to
//! identical bytes. Run via `task proto:gate`; a missing input fails, it never skips.

mod support;

use std::collections::BTreeMap;

use rsf_proto::Limits;

#[test]
#[ignore = "needs RSF_PROTO_SAV=<.sav from the generated build>; run `task proto:gate`"]
fn sav_entities_round_trip_byte_exact() -> Result<(), String> {
    let path = std::env::var("RSF_PROTO_SAV")
        .map_err(|_| "RSF_PROTO_SAV is not set: the gate needs a .sav".to_string())?;
    let data = std::fs::read(&path).map_err(|e| format!("{path}: {e}"))?;
    let (protocol, entities) = support::sav_entities(&data)?;
    if entities.is_empty() {
        return Err(format!("{path}: no entities"));
    }

    // Saves load with no limits; field order must still hold (the writer emits ascending fields), while
    // non-finite floats do occur in real saves and are only counted.
    let ordered = Limits {
        validate_order: true,
        ..Limits::NONE
    };
    let finite = Limits {
        reject_non_finite: true,
        ..Limits::NONE
    };
    let (mut exact, mut unknown, mut strict_fail, mut non_finite) = (0usize, 0u32, 0usize, 0usize);
    let mut failures = Vec::new();
    let mut kinds: BTreeMap<u32, usize> = BTreeMap::new();
    for (i, bytes) in entities.iter().enumerate() {
        let d = match support::decode(bytes, true, Limits::NONE) {
            Ok(d) => d,
            Err(e) => {
                failures.push(format!("entity {i}: decode error {e}"));
                continue;
            }
        };
        unknown += d.unknown_fields;
        if let Err(e) = support::decode(bytes, true, ordered) {
            if strict_fail == 0 {
                eprintln!("first field-order failure: entity {i}: {e}");
            }
            strict_fail += 1;
        }
        non_finite += usize::from(support::decode(bytes, true, finite).is_err());
        for no in support::top_fields(bytes) {
            *kinds.entry(no).or_default() += 1;
        }
        let prefab = d
            .entity
            .base_networkable
            .as_ref()
            .map_or(0, |b| b.prefab_id);
        match support::round_trip(&d.entity) {
            Ok(out) if out == *bytes => exact += 1,
            Ok(out) => {
                let at = support::first_diff(bytes, &out);
                failures.push(format!(
                    "entity {i} (prefab {prefab}, {} bytes, re-encoded {}): first diff at {at}\n  game: {}\n  ours: {}",
                    bytes.len(),
                    out.len(),
                    support::hex_around(bytes, at),
                    support::hex_around(&out, at)
                ));
            }
            Err(e) => failures.push(format!("entity {i} (prefab {prefab}): encode error {e}")),
        }
    }

    eprintln!(
        "{path}: protocol {protocol}, {} entities, {exact} byte-exact, {unknown} unknown fields, \
         {strict_fail} out of field order, {non_finite} with non-finite floats",
        entities.len()
    );
    eprintln!(
        "Entity field number -> entities carrying it ({} distinct): {kinds:?}",
        kinds.len()
    );
    if let Some(first) = failures.first() {
        return Err(format!(
            "{} of {} entities failed; first: {first}",
            failures.len(),
            entities.len()
        ));
    }
    if unknown != 0 || strict_fail != 0 {
        return Err(format!(
            "{unknown} unknown fields / {strict_fail} out of order: schema drift or a wrong-build .sav"
        ));
    }
    Ok(())
}
