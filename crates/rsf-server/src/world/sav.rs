//! Reading a vanilla `.sav` (`+rsf.save`): the framing of `SaveRestore.Load` and every entity
//! decoded with rsf-proto. What gets spawned from it is `entity::saved`.

use std::path::Path;

use rsf_proto::generated::protobuf::Entity as ProtoEntity;
use rsf_proto::{Limits, Reader};

use crate::Error;

/// `SaveRestore` writes protocol 289 for this build (docs/proto/PROTO-PIPELINE.md).
pub const SAVE_PROTOCOL: u32 = 289;

#[derive(Debug, Clone, Default)]
pub struct SavFile {
    pub protocol: u32,
    /// `SaveExtraData` ('J'): `WipeId` and `DiscoveredLivestockSpecials`, when present.
    pub extra: Option<SaveExtraData>,
    /// `SaveCreatedTime` ('D', `Epoch.FromDateTime`), when present.
    pub created: Option<i32>,
    pub entities: Vec<ProtoEntity>,
}

/// `SaveRestore.SaveExtraData`, Newtonsoft's field order.
#[derive(Debug, Clone, Default, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct SaveExtraData {
    #[serde(rename = "WipeId")]
    pub wipe_id: Option<String>,
    #[serde(rename = "DiscoveredLivestockSpecials")]
    pub discovered_livestock_specials: Option<Vec<String>>,
}

pub fn load(path: &Path) -> Result<SavFile, Error> {
    let bytes = std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
    from_bytes(&bytes).map_err(|e| format!("{}: {e}", path.display()).into())
}

/// port: SaveRestore.Load — "SAVR", an optional 'J' + JSON extra data, an optional 'D' + i32
/// epoch, u32 protocol, then `[u32 len][ProtoBuf.Entity]` to the end, decoded with no limits as
/// vanilla's save load. A protocol other than ours is refused, as vanilla refuses an old save.
#[crate::probe::hit]
pub fn from_bytes(d: &[u8]) -> Result<SavFile, Error> {
    let mut c = Cursor { d, i: 0 };
    if c.take(4)? != b"SAVR" {
        return Err("not a SAVR file".into());
    }
    let mut extra = None;
    if c.peek() == Some(b'J') {
        c.take(1)?;
        let n = c.dotnet_len()?;
        let json = String::from_utf8_lossy(c.take(n)?).into_owned();
        extra = Some(serde_json::from_str(&json).map_err(|e| format!("save extra data: {e}"))?);
    }
    let mut created = None;
    if c.peek() == Some(b'D') {
        c.take(1)?;
        created = Some(c.u32()? as i32);
    }
    let protocol = c.u32()?;
    if protocol != SAVE_PROTOCOL {
        return Err(format!("save protocol {protocol}, want {SAVE_PROTOCOL}").into());
    }
    let mut entities = Vec::new();
    while c.i < d.len() {
        let n = c.u32()? as usize;
        let at = c.i;
        let bytes = c.take(n)?;
        let mut r = Reader::new(bytes, Limits::NONE);
        let mut e = ProtoEntity::default();
        rsf_proto::merge_len(&mut e, &mut r, n, false)
            .map_err(|err| format!("entity at byte {at}: {err}"))?;
        entities.push(e);
    }
    Ok(SavFile {
        protocol,
        extra,
        created,
        entities,
    })
}

struct Cursor<'a> {
    d: &'a [u8],
    i: usize,
}

impl<'a> Cursor<'a> {
    fn take(&mut self, n: usize) -> Result<&'a [u8], Error> {
        let end = self
            .i
            .checked_add(n)
            .filter(|&e| e <= self.d.len())
            .ok_or_else(|| format!("truncated: {n} bytes at {}", self.i))?;
        let s = &self.d[self.i..end];
        self.i = end;
        Ok(s)
    }

    fn u32(&mut self) -> Result<u32, Error> {
        let b = self.take(4)?;
        Ok(u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
    }

    /// BinaryWriter's 7-bit length prefix.
    fn dotnet_len(&mut self) -> Result<usize, Error> {
        let (mut len, mut shift) = (0usize, 0);
        loop {
            let b = self.take(1)?[0];
            len |= usize::from(b & 0x7f) << shift;
            if b & 0x80 == 0 {
                return Ok(len);
            }
            shift += 7;
            if shift > 28 {
                return Err("bad string length".into());
            }
        }
    }

    fn peek(&self) -> Option<u8> {
        self.d.get(self.i).copied()
    }
}
