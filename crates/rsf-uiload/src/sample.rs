//! Which prefabs the `Prefab.Layout` vectors cover: a deterministic pick over the loaded set.

use std::collections::BTreeSet;

use crate::model::{Port, Prefab};

/// The oracle's watchdog is 5 s a scenario, through reflection.
const MAX_NODES: usize = 400;

fn has(prefab: &Prefab, classes: &[&str]) -> bool {
    prefab.own_nodes().iter().flat_map(|n| &n.comps).any(|c| classes.contains(&c.class.as_str()))
}

/// Evenly spaced picks of `from`, `n` at most.
fn spread(from: &[usize], n: usize, into: &mut BTreeSet<usize>) {
    for k in 0..n.min(from.len()) {
        into.insert(from[k * from.len() / n.min(from.len())]);
    }
}

/// Indices into `prefabs` (sorted by path): half spread over node counts, the rest spread by path over the
/// prefabs with layout groups, ScrollRects, uGUI controls, Rust.UI controls and Flexbox. `count` 0 = all that fit.
pub fn pick(prefabs: &[Prefab], count: usize) -> Vec<usize> {
    let fits: Vec<usize> = (0..prefabs.len()).filter(|&i| prefabs[i].nodes.len() <= MAX_NODES && (prefabs[i].has(Port::Ui) || prefabs[i].has(Port::Flex))).collect();
    if count == 0 {
        return fits;
    }
    let mut picked = BTreeSet::new();
    let mut by_size = fits.clone();
    by_size.sort_by_key(|&i| (prefabs[i].nodes.len(), i));
    spread(&by_size, count / 2, &mut picked);
    let features: [&[&str]; 5] = [
        &["HorizontalLayoutGroup", "VerticalLayoutGroup", "GridLayoutGroup", "ContentSizeFitter"],
        &["ScrollRect"],
        &["Slider", "Toggle", "Scrollbar", "Button"],
        &["RustLayout", "RustButton", "RustToggle", "RustSlider", "RustText"],
        &["FlexElement", "FlexColumnsElement"],
    ];
    for classes in features {
        let with: Vec<usize> = fits.iter().copied().filter(|&i| has(&prefabs[i], classes)).collect();
        spread(&with, count / 10, &mut picked);
    }
    picked.into_iter().collect()
}
