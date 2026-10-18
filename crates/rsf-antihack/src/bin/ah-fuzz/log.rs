//! ah-fuzz's side of the trace: labels, received corrections, kicks (oracle::trace::Event lines).

use std::io::Write;

use rsf_antihack::oracle::trace::{Event, bits};

pub struct ClientLog {
    out: std::io::BufWriter<std::fs::File>,
}

impl ClientLog {
    pub fn create(path: &std::path::Path) -> std::io::Result<ClientLog> {
        Ok(ClientLog {
            out: std::io::BufWriter::new(std::fs::File::create(path)?),
        })
    }

    fn put(&mut self, e: &Event) {
        // A failed log line only loses a label; the server tap is the oracle.
        if let Ok(line) = serde_json::to_string(e) {
            _ = writeln!(self.out, "{line}");
            _ = self.out.flush();
        }
    }

    pub fn own(&mut self, id: u64) {
        self.put(&Event::Own { id });
    }

    pub fn mark(&mut self, seq: i64, label: String) {
        self.put(&Event::Mark { seq, label });
    }

    pub fn force(&mut self, seq: i64, pos: rsf_physics::Vec3) {
        self.put(&Event::Force {
            seq,
            pos: bits(pos),
        });
    }

    pub fn kick(&mut self, reason: &str) {
        self.put(&Event::Kick {
            f: 0,
            id: 0,
            reason: reason.into(),
        });
    }
}
