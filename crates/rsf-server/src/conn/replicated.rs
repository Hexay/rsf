//! `ConsoleSystem.Index.Server.Replicated`: the convars every client mirrors.

use bevy_ecs::prelude::Resource;

/// Generated from out/truth/25675327/convars.json (see the file header).
const VANILLA: &str = include_str!("../../data/replicated.tsv");

#[derive(Resource, Debug, Clone)]
pub struct ReplicatedVars(pub Vec<(String, String)>);

impl ReplicatedVars {
    /// Vanilla defaults, in the dump's (alphabetical) order [inferred: the client keys by name,
    /// so order should not matter].
    pub fn vanilla() -> Self {
        let vars = VANILLA
            .lines()
            .filter(|l| !l.starts_with('#') && !l.is_empty())
            .filter_map(|l| l.split_once('\t'))
            .map(|(k, v)| (k.to_owned(), v.to_owned()))
            .collect();
        Self(vars)
    }
}
