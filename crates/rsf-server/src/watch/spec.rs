//! The watch spec, one line shared with the tap's `RSF_WATCH` (tools/tap/src/WatchTap.cs):
//! `;`-separated `ids=1,2` · `prefab=rabbit,scarecrow` (short names) · `players` ·
//! `frames=a-b` · `time=a-b` (`Time.time` s; either end may be empty) · `every=N` ·
//! `statics=Type.Member…,…` · `fields=member.path,…`. Grammar: docs/net/REPLAY.md § Watch.

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Spec {
    pub ids: Vec<u64>,
    pub prefabs: Vec<String>,
    pub players: bool,
    pub frames: (Option<u64>, Option<u64>),
    pub time: (Option<f32>, Option<f32>),
    pub every: u64,
    pub statics: Vec<String>,
    pub fields: Vec<String>,
}

fn list(v: &str) -> Vec<String> {
    v.split(',').map(str::trim).filter(|s| !s.is_empty()).map(str::to_owned).collect()
}

fn range<T: std::str::FromStr>(v: &str) -> Result<(Option<T>, Option<T>), String> {
    let (a, b) = v.split_once('-').ok_or_else(|| format!("range {v:?}: want a-b"))?;
    let end = |s: &str| (!s.trim().is_empty()).then(|| s.trim().parse::<T>().map_err(|_| format!("range {v:?}"))).transpose();
    Ok((end(a)?, end(b)?))
}

impl Spec {
    pub fn parse(text: &str) -> Result<Self, String> {
        let mut s = Self { every: 1, ..Self::default() };
        for item in text.split(';').map(str::trim).filter(|i| !i.is_empty()) {
            let (k, v) = item.split_once('=').unwrap_or((item, ""));
            match k.trim() {
                "ids" | "id" => s.ids = list(v).iter().map(|i| i.parse().map_err(|_| format!("id {i:?}"))).collect::<Result<_, _>>()?,
                "prefab" | "prefabs" => s.prefabs = list(v).into_iter().map(|p| p.to_lowercase()).collect(),
                "players" => s.players = true,
                "frames" => s.frames = range(v)?,
                "time" => s.time = range(v)?,
                "every" => s.every = v.trim().parse::<u64>().map_err(|_| format!("every {v:?}"))?.max(1),
                "statics" => s.statics = list(v),
                "fields" => s.fields = list(v),
                other => return Err(format!("watch: unknown key {other:?}")),
            }
        }
        Ok(s)
    }

    /// Whether frame `f` at `Time.time` `tt` is recorded.
    pub fn due(&self, f: u64, tt: f32) -> bool {
        let inside = |r: (Option<f32>, Option<f32>)| r.0.is_none_or(|a| tt >= a) && r.1.is_none_or(|b| tt <= b);
        self.frames.0.is_none_or(|a| f >= a)
            && self.frames.1.is_none_or(|b| f <= b)
            && inside(self.time)
            && (f - self.frames.0.unwrap_or(0)).is_multiple_of(self.every)
    }

    /// A prefab path's short name (file name without `.prefab`) is selected.
    pub fn prefab(&self, path: &str) -> bool {
        let short = path.rsplit('/').next().unwrap_or(path);
        let short = short.strip_suffix(".prefab").unwrap_or(short);
        self.prefabs.iter().any(|p| p.eq_ignore_ascii_case(short))
    }
}

#[cfg(test)]
mod tests {
    use super::Spec;

    #[test]
    fn parses_every_key() {
        let s = Spec::parse("ids=12668,3606; prefab=Rabbit; players; frames=10-; time=-20.5; every=2; statics=A.B.C; fields=x.y,z").unwrap();
        assert_eq!(s.ids, vec![12668, 3606]);
        assert!(s.players && s.prefab("assets/rust.ai/agents/rabbit/rabbit.prefab"));
        assert_eq!((s.frames, s.time, s.every), ((Some(10), None), (None, Some(20.5)), 2));
        assert_eq!((s.statics.len(), s.fields.len()), (1, 2));
        assert!(s.due(12, 1.0) && !s.due(11, 1.0) && !s.due(12, 21.0) && !s.due(8, 1.0));
        assert!(Spec::parse("bogus=1").is_err());
    }
}
