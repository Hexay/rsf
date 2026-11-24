//! `data/vector-probes/server/include.txt`: probe keys a fn's packet can't show (a callee past the
//! closure's frontier, a base class's field reached through a plain-class `this`, a Save-only edge,
//! a value no default arg records: `watch this` on a TrainTrackSpline), added to every generated probe
//! whose fn matches. Line: `<fn glob> state|graph|statics|watch <path> # why`.

use super::Keys;
use crate::probes_gen::glob;

pub(super) struct Include {
    fns: String,
    kind: Kind,
    path: String,
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Kind {
    State,
    Graph,
    Statics,
    Watch,
}

pub(super) fn parse(text: &str) -> Result<Vec<Include>, String> {
    let mut out = Vec::new();
    for (i, line) in text.lines().enumerate() {
        let body = line.split_once('#').map_or(line, |(b, _)| b).trim();
        if body.is_empty() {
            continue;
        }
        let mut w = body.split_whitespace();
        let (Some(fns), Some(kind), Some(path), None) = (w.next(), w.next(), w.next(), w.next()) else {
            return Err(format!("include line {}: want `<fn glob> state|graph|statics|watch <path>`: {line}", i + 1));
        };
        let kind = match kind {
            "state" => Kind::State,
            "graph" => Kind::Graph,
            "statics" => Kind::Statics,
            "watch" => Kind::Watch,
            k => return Err(format!("include line {}: unknown key {k}", i + 1)),
        };
        out.push(Include { fns: fns.to_owned(), kind, path: path.to_owned() });
    }
    Ok(out)
}

pub(super) fn apply(incs: &[Include], f: &str, k: &mut Keys) {
    for inc in incs.iter().filter(|i| glob(&i.fns, f)) {
        let set = match inc.kind {
            Kind::State => &mut k.state,
            Kind::Graph => &mut k.graph,
            Kind::Statics => &mut k.statics,
            Kind::Watch => &mut k.watch,
        };
        set.insert(inc.path.clone());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn includes_add_keys_by_fn_glob() -> Result<(), String> {
        let incs = parse("# head\nAutoTurret.* graph targetTrigger.entityContents # why\nAutoTurret.IdleTick state totalAmmo\n")?;
        let mut k = Keys::default();
        apply(&incs, "AutoTurret.TargetScan", &mut k);
        assert_eq!(k.graph.iter().collect::<Vec<_>>(), ["targetTrigger.entityContents"]);
        assert!(k.state.is_empty());
        apply(&incs, "AutoTurret.IdleTick", &mut k);
        assert_eq!(k.state.iter().collect::<Vec<_>>(), ["totalAmmo"]);
        apply(&parse("TrainTrackSpline.* watch this")?, "TrainTrackSpline.MoveAlongSpline", &mut k);
        assert_eq!(k.watch.iter().collect::<Vec<_>>(), ["this"]);
        assert!(parse("A.B bogus x").is_err());
        assert!(parse("A.B state").is_err());
        Ok(())
    }
}
