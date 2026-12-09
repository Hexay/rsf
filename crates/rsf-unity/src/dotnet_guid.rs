//! `System.Guid` as Unity's mscorlib lays it out: `_a` (int), `_b`, `_c` (short) little-endian
//! from bytes 0..8, `_d.._k` bytes 8..16 in order. Oracle proof: tools/mono-oracle `sysrandom`.

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct Guid(pub [u8; 16]);

impl Guid {
    /// port: System.Guid..ctor(System.Byte[])
    pub fn from_bytes(b: [u8; 16]) -> Self {
        Self(b)
    }

    /// port: System.Guid.NewGuid — `random` is `Interop.GetRandomBytes`' 16 bytes; sets version 4
    /// (`_c` high nibble) and the RFC 4122 variant (`_d` top bits).
    pub fn new_v4(random: [u8; 16]) -> Self {
        let mut b = random;
        b[7] = (b[7] & 0x0f) | 0x40;
        b[8] = (b[8] & 0x3f) | 0x80;
        Self(b)
    }

    /// port: System.Guid.ToString(System.String) — format "N": 32 lowercase hex digits.
    pub fn to_string_n(&self) -> String {
        let b = &self.0;
        let order = [3, 2, 1, 0, 5, 4, 7, 6, 8, 9, 10, 11, 12, 13, 14, 15];
        order.iter().map(|&i| format!("{:02x}", b[i])).collect()
    }
}
