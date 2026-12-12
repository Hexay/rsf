//! `LivestockAnimal`'s naming and dynasties (a calf inherits "X Junior", "X the 3rd", …).

use super::Convars;
use super::names::{MAX_ANIMAL_NAME_LENGTH, MAX_GENERATION, NameEnv, Names, null_or_empty, utf16_len};

/// `LivestockAnimal`'s dynasty fields.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Lineage {
    /// port: Rust.Ai.Gen2.LivestockAnimal.Generation
    pub generation: i32,
    /// port: Rust.Ai.Gen2.LivestockAnimal.NameLocale
    pub name_locale: Option<String>,
    /// port: Rust.Ai.Gen2.LivestockAnimal.LineStem
    pub line_stem: Option<String>,
    /// port: Rust.Ai.Gen2.LivestockAnimal.HeirNamed
    pub heir_named: bool,
}

/// port: Rust.Ai.Gen2.LivestockAnimal.Ordinal
pub fn ordinal(number: i32) -> String {
    let n = number % 100;
    if (11..=13).contains(&n) {
        return format!("{number}th");
    }
    match number % 10 {
        1 => format!("{number}st"),
        2 => format!("{number}nd"),
        3 => format!("{number}rd"),
        _ => format!("{number}th"),
    }
}

/// port: Rust.Ai.Gen2.LivestockAnimal.DynastyName
pub fn dynasty_name(stem: Option<&str>, generation: i32) -> Option<String> {
    let s = stem.filter(|s| !s.is_empty() && generation >= 2);
    let Some(s) = s else { return stem.map(str::to_string) };
    if generation == 2 { Some(format!("{s} Junior")) } else { Some(format!("{s} the {}", ordinal(generation))) }
}

/// port: Rust.Ai.Gen2.LivestockAnimal.DynastyPattern
fn dynasty_pattern(generation: i32) -> Option<String> {
    if generation < 2 {
        return None;
    }
    if generation != 2 { Some(format!("{{0}} the {}", ordinal(generation))) } else { Some("{0} Junior".into()) }
}

/// port: Rust.Ai.Gen2.LivestockAnimal.StripPattern
fn strip_pattern(name: Option<&str>, pattern: Option<&str>) -> Option<String> {
    let (name, pattern) = (name.filter(|s| !s.is_empty())?, pattern.filter(|s| !s.is_empty())?);
    let at = pattern.find("{0}")?;
    let (pre, post) = (&pattern[..at], &pattern[at + 3..]);
    if name.len() <= pre.len() + post.len() || !name.starts_with(pre) || !name.ends_with(post) {
        return None;
    }
    Some(name[pre.len()..name.len() - post.len()].to_string())
}

impl super::Livestock {
    /// port: Rust.Ai.Gen2.LivestockAnimal.LineageStem
    pub fn lineage_stem(&self) -> Option<String> {
        if self.lineage.generation < 2 {
            return self.animal_name.clone();
        }
        if !null_or_empty(self.lineage.line_stem.as_deref()) {
            return self.lineage.line_stem.clone();
        }
        strip_pattern(self.animal_name.as_deref(), dynasty_pattern(self.lineage.generation).as_deref())
            .or_else(|| self.animal_name.clone())
    }

    /// port: Rust.Ai.Gen2.LivestockAnimal.FoundLine
    pub fn found_line(&mut self, locale: Option<String>) {
        self.lineage.line_stem = self.animal_name.clone();
        self.lineage.name_locale = locale;
        self.lineage.generation = 0;
        self.lineage.heir_named = false;
    }

    /// port: Rust.Ai.Gen2.LivestockAnimal.TakeLineageFrom
    pub fn take_lineage_from(&mut self, other: &super::Livestock) {
        self.lineage.line_stem = other.lineage_stem();
        self.lineage.name_locale = other.lineage.name_locale.clone();
        self.lineage.generation = other.lineage.generation;
    }

    /// port: Rust.Ai.Gen2.LivestockAnimal.InitName
    pub fn init_name(&mut self, env: &mut (impl NameEnv + super::sync::SyncQueue), names: &mut Names, cv: &Convars) {
        if !env.is_loading_save() && null_or_empty(self.animal_name.as_deref()) {
            let (name, locale) = names.roll_animal_name(env, cv, self.is_male);
            self.set_animal_name(env, Some(name));
            self.found_line(Some(locale));
        }
    }

    /// port: Rust.Ai.Gen2.LivestockAnimal.TryInheritName — `parent` is the father for a male
    /// calf, else the mother (None = null).
    pub fn try_inherit_name(
        &mut self,
        q: &mut impl super::sync::SyncQueue,
        names: &mut Names,
        cv: &Convars,
        parent: Option<&mut super::Livestock>,
    ) -> bool {
        if !cv.dynastic_names {
            return false;
        }
        let Some(p) = parent.filter(|p| !null_or_empty(p.animal_name.as_deref())) else { return false };
        if p.lineage.heir_named || p.lineage.name_locale.as_deref() == Some("devs") {
            return false;
        }
        let generation = p.lineage.generation.max(1) + 1;
        if generation > MAX_GENERATION {
            return false;
        }
        let text = dynasty_name(p.lineage_stem().as_deref(), generation).unwrap_or_default();
        if utf16_len(&text) > MAX_ANIMAL_NAME_LENGTH {
            names.report_too_long(&text);
            return false;
        }
        self.set_animal_name(q, Some(text));
        p.lineage.heir_named = true;
        self.take_lineage_from(p);
        self.lineage.generation = generation;
        true
    }
}
