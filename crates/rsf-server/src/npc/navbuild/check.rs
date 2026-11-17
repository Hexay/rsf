//! `+rsf.navtiles` as a checker: each tile ours lands is compared byte for byte with vanilla's
//! recorded landing of the same tile (the k-th of ours against vanilla's k-th).

use std::collections::HashMap;

use base64::Engine;

/// Vanilla's recorded AddTile payloads per tile, and how ours compared.
#[derive(Default)]
pub struct Check {
    want: HashMap<[i32; 2], Vec<(u64, Vec<u8>)>>,
    landed: HashMap<[i32; 2], usize>,
    pub equal: usize,
    pub differ: usize,
    /// Landings vanilla has no k-th record for.
    pub extra: usize,
    /// Ours' NoGeometry/build failures where vanilla added a tile.
    pub failed: usize,
    /// Vanilla's FailTile count per tile, and ours' fails that had one / did not.
    want_fails: HashMap<[i32; 2], usize>,
    fails_matched: usize,
    fails_extra: usize,
}

impl Check {
    pub fn load(path: &std::path::Path) -> Result<Self, String> {
        let text = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
        let mut c = Check::default();
        for r in rsf_nav::replay::records(&text).into_iter().filter(|r| r.name == "AddTile" || r.name == "FailTile") {
            let t = [r.v["tx"].as_i64().unwrap_or(0) as i32, r.v["ty"].as_i64().unwrap_or(0) as i32];
            if r.name == "FailTile" {
                *c.want_fails.entry(t).or_default() += 1;
                continue;
            }
            let Some(d) = r.v.get("data").and_then(|d| d.as_str()) else { continue };
            let Ok(d) = base64::engine::general_purpose::STANDARD.decode(d) else { continue };
            c.want.entry(t).or_default().push((r.frame.unwrap_or(0), d));
        }
        Ok(c)
    }

    pub fn recorded(&self) -> usize {
        self.want.values().map(Vec::len).sum()
    }

    /// Ours landed `got` (None: FailTile) on `t` at det frame `frame`.
    pub fn land(&mut self, t: [i32; 2], frame: u64, got: Option<&[u8]>) {
        let k = self.landed.entry(t).or_default();
        let want = self.want.get(&t).and_then(|w| w.get(*k));
        let Some(got) = got else {
            match self.want_fails.get_mut(&t).filter(|n| **n > 0) {
                Some(n) => {
                    *n -= 1;
                    self.fails_matched += 1;
                }
                None => self.fails_extra += 1,
            }
            if let Some((f, _)) = want {
                self.failed += 1;
                tracing::debug!(target: "rsf_server::navbuild", "navtiles check f{frame} {t:?}: ours failed, vanilla added (f{f})");
            }
            return;
        };
        *k += 1;
        let verdict = match want {
            Some((_, w)) if w.as_slice() == got => {
                self.equal += 1;
                "equal".to_owned()
            }
            Some((f, w)) => {
                self.differ += 1;
                if let Ok(dir) = std::env::var("RSF_NAVTILES_DUMP") {
                    let name = format!("{dir}/f{frame}_{}_{}_{k}", t[0], t[1]);
                    let _ = std::fs::write(format!("{name}.ours"), got).and_then(|_| std::fs::write(format!("{name}.vanilla"), w));
                }
                format!("differ: vanilla f{f} {} bytes", w.len())
            }
            None => {
                self.extra += 1;
                "ours only".to_owned()
            }
        };
        tracing::debug!(target: "rsf_server::navbuild", "navtiles check f{frame} {t:?} #{k}: ours {} bytes, {verdict}", got.len());
    }

    pub fn summary(&self) -> String {
        format!(
            "navtiles check: {} byte-equal, {} differ, {} ours-only, {} ours failed, of {} recorded; FailTile {} as vanilla, {} ours-only, {} vanilla-only",
            self.equal,
            self.differ,
            self.extra,
            self.failed,
            self.recorded(),
            self.fails_matched,
            self.fails_extra,
            self.want_fails.values().sum::<usize>()
        )
    }
}
