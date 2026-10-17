//! schema.json as written by tools/protoschema (field meanings: tools/protoschema/README.md).

use serde::Deserialize;

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Schema {
    pub build: String,
    pub assembly: String,
    pub sha256: String,
    pub messages: Vec<MessageDef>,
    pub enums: Vec<EnumDef>,
    pub wrappers: Vec<WrapperDef>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MessageDef {
    pub name: String,
    /// class | struct | external
    pub kind: String,
    pub fields: Vec<FieldDef>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FieldDef {
    pub no: u32,
    pub name: String,
    #[serde(rename = "type")]
    pub ty: String,
    #[serde(rename = "ref")]
    pub reference: Option<String>,
    pub wrapper: Option<String>,
    pub wire: u32,
    pub repeated: bool,
    pub required: bool,
    pub ser: String,
    pub delta: String,
    pub reserve: Option<usize>,
    pub delta_prev: Option<String>,
    pub default: Option<String>,
    /// Write position in Serialize/SerializeDelta, set only when it is not field-number order.
    pub emit: Option<u32>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EnumDef {
    pub name: String,
    pub underlying: String,
    pub values: Vec<EnumValue>,
}

#[derive(Deserialize)]
pub struct EnumValue {
    pub name: String,
    pub value: i64,
}

#[derive(Deserialize)]
pub struct WrapperDef {
    pub name: String,
}

impl FieldDef {
    /// The precomputed key bytes the game writes with `WriteByte`.
    pub fn tag(&self) -> Vec<u8> {
        let mut key = (self.no << 3) | self.wire;
        let mut out = Vec::new();
        while key >= 0x80 {
            out.push((key as u8) | 0x80);
            key >>= 7;
        }
        out.push(key as u8);
        out
    }
}
