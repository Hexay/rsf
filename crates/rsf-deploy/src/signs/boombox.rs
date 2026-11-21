//! `BoomBox` (the component a deployable or held boom box carries): its saved radio station.
//! Census puts it with signs; its power side is rsf-io's `device/media.rs`.

/// `ProtoBuf.BoomBox`'s fields and the component's copies of them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Radio {
    /// `CurrentRadioIp`
    pub ip: String,
    /// `AssignedRadioBy`
    pub assigned_by: u64,
}

impl Default for Radio {
    fn default() -> Self {
        Self { ip: "rustradio.facepunch.com".into(), assigned_by: 0 }
    }
}

/// port: BoomBox.Load — a save without `boomBox` keeps both.
pub fn load(radio: &mut Radio, msg: Option<&Radio>) {
    if let Some(m) = msg {
        radio.ip.clone_from(&m.ip);
        radio.assigned_by = m.assigned_by;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn load_copies_only_a_present_message() {
        let mut r = Radio::default();
        load(&mut r, None);
        assert_eq!(r, Radio::default());
        let m = Radio { ip: "x".into(), assigned_by: 9 };
        load(&mut r, Some(&m));
        assert_eq!(r, m);
    }
}
