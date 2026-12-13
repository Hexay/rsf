//! How much of the install's UI the engine-free trees hold: component instances by class over every UI prefab.

use std::collections::BTreeMap;
use std::fmt::Write;

use crate::model::{Port, Prefab, Stats};

#[derive(Clone, Debug, Default)]
struct Row {
    instances: usize,
    prefabs: usize,
    ported: bool,
}

#[derive(Default)]
pub struct Census {
    pub prefabs: usize,
    pub failed: Vec<String>,
    nodes: usize,
    /// Prefabs whose every component is instantiated.
    whole: usize,
    with_flex: usize,
    /// (DLL, `Namespace.Class`); a native class has no DLL.
    rows: BTreeMap<(String, String), Row>,
    stats: Stats,
}

fn percent(part: usize, of: usize) -> String {
    if of == 0 { "-".to_string() } else { format!("{:.1}%", part as f64 * 100.0 / of as f64) }
}

impl Census {
    pub fn add(&mut self, prefab: &Prefab) {
        self.prefabs += 1;
        self.nodes += prefab.own_nodes().len();
        self.with_flex += usize::from(prefab.has(Port::Flex));
        self.whole += usize::from(!prefab.has(Port::Opaque));
        let mut seen = BTreeMap::new();
        for c in prefab.own_nodes().iter().flat_map(|n| &n.comps) {
            *seen.entry((c.assembly.clone(), c.script.clone())).or_insert(0usize) += 1;
            self.rows.entry((c.assembly.clone(), c.script.clone())).or_default().ported = c.port != Port::Opaque;
        }
        for (key, instances) in seen {
            let row = self.rows.entry(key).or_default();
            row.instances += instances;
            row.prefabs += 1;
        }
        for (what, n) in &prefab.stats.refs {
            *self.stats.refs.entry(what.clone()).or_default() += n;
        }
        for (script, shape) in &prefab.stats.shapes {
            self.stats.shapes.entry(script.clone()).or_insert_with(|| shape.clone());
        }
        self.stats.plain_transforms += prefab.stats.plain_transforms;
        self.stats.rotated += prefab.stats.rotated;
    }

    /// (instances, instantiated) over the rows `of` keeps.
    fn sum(&self, of: impl Fn(&str) -> bool) -> (usize, usize) {
        let rows = self.rows.iter().filter(|((dll, _), _)| of(dll));
        rows.fold((0, 0), |(all, ported), (_, row)| (all + row.instances, ported + if row.ported { row.instances } else { 0 }))
    }

    /// The unported classes of one DLL, most instances first: `class, instances, prefabs, fields` per line.
    pub fn scripts(&self, dll: &str, top: usize) -> String {
        let mut rows: Vec<_> = self.rows.iter().filter(|((d, _), row)| d == dll && !row.ported).collect();
        rows.sort_by(|a, b| b.1.instances.cmp(&a.1.instances).then(a.0.cmp(b.0)));
        let mut o = String::new();
        for ((_, script), row) in rows.into_iter().take(top) {
            let fields = self.stats.shapes.get(script).map_or_else(String::new, |f| f.join(", "));
            let _ = writeln!(o, "{script}\t{}\t{}\t{fields}", row.instances, row.prefabs);
        }
        o
    }

    /// The `## Prefab census` section of docs/client/UI-PORT.md; `how` says where the prefabs came from.
    pub fn markdown(&self, how: &str) -> String {
        let mut o = String::new();
        let (scripts, scripts_ported) = self.sum(|dll| !dll.is_empty());
        let (native, native_ported) = self.sum(str::is_empty);
        let _ = writeln!(o, "## Prefab census");
        let _ = writeln!(o, "Regenerate: `cargo run --profile iter -p rsf-uiload --bin uicensus` (reads the player's install; {how}).\n");
        let _ = writeln!(
            o,
            "**{} of the script components instantiate** ({scripts_ported} of {scripts} MonoBehaviours over {} UI prefabs, {} nodes); {} of the native \
             ones ({native_ported} of {native}: Canvas, CanvasGroup, CanvasRenderer). {} prefabs instantiate whole; {} carry Flexbox components; {} failed to read.",
            percent(scripts_ported, scripts),
            self.prefabs,
            self.nodes,
            percent(native_ported, native),
            self.whole,
            self.with_flex,
            self.failed.len(),
        );
        let _ = writeln!(o, "Unmodelled in the hierarchy: {} nodes on a plain Transform, {} with a rotation.\n", self.stats.plain_transforms, self.stats.rotated);

        let _ = writeln!(o, "| DLL | component instances | instantiated | share | classes | classes ported |\n|---|---|---|---|---|---|");
        let mut dlls: BTreeMap<&str, (usize, usize, usize, usize)> = BTreeMap::new();
        for ((dll, _), row) in &self.rows {
            let d = dlls.entry(if dll.is_empty() { "(native)" } else { dll }).or_default();
            *d = (d.0 + row.instances, d.1 + if row.ported { row.instances } else { 0 }, d.2 + 1, d.3 + usize::from(row.ported));
        }
        let mut dlls: Vec<_> = dlls.into_iter().collect();
        dlls.sort_by(|a, b| b.1.0.cmp(&a.1.0).then(a.0.cmp(b.0)));
        for (dll, (all, ported, classes, classes_ported)) in dlls {
            let _ = writeln!(o, "| {dll} | {all} | {ported} | {} | {classes} | {classes_ported} |", percent(ported, all));
        }

        let _ = writeln!(o, "\nTop unported classes:\n\n| class | DLL | instances | prefabs |\n|---|---|---|---|");
        let mut open: Vec<_> = self.rows.iter().filter(|(_, row)| !row.ported).collect();
        open.sort_by(|a, b| b.1.instances.cmp(&a.1.instances).then(a.0.cmp(b.0)));
        for ((dll, script), row) in open.iter().take(30) {
            let _ = writeln!(o, "| {script} | {} | {} | {} |", if dll.is_empty() { "(native)" } else { dll }, row.instances, row.prefabs);
        }

        let _ = writeln!(o, "\nInstantiated classes:\n\n| class | instances | prefabs |\n|---|---|---|");
        let mut done: Vec<_> = self.rows.iter().filter(|(_, row)| row.ported).collect();
        done.sort_by(|a, b| b.1.instances.cmp(&a.1.instances).then(a.0.cmp(b.0)));
        for ((_, script), row) in done {
            let _ = writeln!(o, "| {script} | {} | {} |", row.instances, row.prefabs);
        }

        let total: usize = self.stats.refs.values().sum();
        let _ = writeln!(o, "\nObject references in the components' fields ({total}):\n\n| names | count | share |\n|---|---|---|");
        let mut refs: Vec<_> = self.stats.refs.iter().collect();
        refs.sort_by(|a, b| b.1.cmp(a.1).then(a.0.cmp(b.0)));
        for (what, n) in refs {
            let _ = writeln!(o, "| {what} | {n} | {} |", percent(*n, total));
        }
        o
    }
}
