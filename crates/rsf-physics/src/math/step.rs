//! `#[trace_locals]` logs Vec3 and Quat by type name (`rsf_vectors::step::val`): Unity's field order
//! (Vector3 x,y,z; Quaternion x,y,z,w), as vanilla's boxed-struct step logs them.

#[cfg(test)]
mod tests {
    use super::super::{Quat, Vec3};

    fn le(v: &[f32]) -> Vec<u8> {
        v.iter().flat_map(|f| f.to_bits().to_le_bytes()).collect()
    }

    #[test]
    fn vec3_and_quat_log_their_fields_in_unity_order() {
        let v = Vec3 { x: 1.0, y: -2.5, z: 3.25 };
        let q = Quat { x: 0.1, y: 0.2, z: 0.3, w: 0.9 };
        assert_eq!(rsf_vectors::step::val(&v), Some(le(&[1.0, -2.5, 3.25])));
        assert_eq!(rsf_vectors::step::val(&q), Some(le(&[0.1, 0.2, 0.3, 0.9])));
        assert_eq!(rsf_vectors::step::val(&[v, v]), Some(le(&[1.0, -2.5, 3.25, 1.0, -2.5, 3.25])));
    }
}
