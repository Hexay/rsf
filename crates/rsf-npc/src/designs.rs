//! `AIDesigns`: the process-wide cache of `cfg/ai/<name>` design protos.

use std::collections::HashMap;

use rsf_proto::generated::protobuf as pb;
use rsf_proto::{Limits, Message};

/// `AIDesigns.DesignFolderPath`.
pub const DESIGN_FOLDER_PATH: &str = "cfg/ai/";

/// `AIDesigns.designs`.
#[derive(Debug, Clone, Default)]
pub struct Designs {
    pub designs: HashMap<String, pb::AIDesign>,
}

impl Designs {
    /// port: AIDesigns.GetByName
    /// `read` answers `File.Exists` + `File.Open` for the relative path (None: missing or
    /// unreadable). A failed read or decode is the catch arm: nothing cached (its LogWarning dropped).
    pub fn get_by_name(&mut self, design_name: &str, read: &mut dyn FnMut(&str) -> Option<Vec<u8>>) -> Option<&pb::AIDesign> {
        if self.designs.contains_key(design_name) {
            return self.designs.get(design_name);
        }
        let text = format!("{DESIGN_FOLDER_PATH}{design_name}");
        let bytes = read(&text)?;
        let value = pb::AIDesign::decode(&bytes, Limits::default()).ok()?;
        Some(self.designs.entry(design_name.to_owned()).or_insert(value))
    }
}
