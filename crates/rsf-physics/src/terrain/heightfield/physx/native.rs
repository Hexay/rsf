//! The field as tools/unity-native's `load_hf` reads it, so its `hf`/`hr` lines run without a vanilla dump.

use super::{PxField, center_extents};
use crate::math::v3;

impl PxField {
    /// `(answers.samples, answers.terrain)`: `PxHeightFieldSample[]` (tess bit set, material 0) and the words of the
    /// shape (`PxHeightFieldGeometry` at 38) and of `Gu::HeightField` that `raycast_heightField` reads.
    pub(crate) fn native_files(&self) -> (Vec<u8>, String) {
        let samples = self.samples.iter().flat_map(|s| {
            let [lo, hi] = s.to_le_bytes();
            [lo, hi, 0x80, 0]
        });
        let mut shape = [0u32; 48];
        shape[38] = 6;
        shape[42] = self.height_scale.to_bits();
        shape[43] = self.row_scale.to_bits();
        shape[44] = self.column_scale.to_bits();
        let last = (self.res - 1) as f32;
        let (c, e) = center_extents(v3(0.0, f32::from(self.min_height), 0.0), v3(last, f32::from(self.max_height), last));
        let mut field = [0u32; 96];
        for (slot, v) in field[8..14].iter_mut().zip([c.x, c.y, c.z, e.x, e.y, e.z]) {
            *slot = v.to_bits();
        }
        let (rows, limit) = (self.res as u32, (self.res - 2) as f32);
        field[14..19].copy_from_slice(&[rows, rows, limit.to_bits(), limit.to_bits(), (self.res as f32).to_bits()]);
        let words = |w: &[u32]| w.iter().map(|w| format!("{w:08x}")).collect::<Vec<_>>().join(" ");
        (samples.collect(), format!("field shape {} ptr 40 {}\n", words(&shape), words(&field)))
    }
}
