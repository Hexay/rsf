//! `LivestockNames` (name packs from StreamingAssets, read through the host), `LivestockLocaleWeights`
//! (which locale a new animal is named in) and `LivestockAnimal`'s naming and dynasties.

use std::collections::{HashMap, HashSet};

use super::Convars;
use crate::rng::Draws;

/// `LivestockNames.ShippedLocales`.
pub const SHIPPED_LOCALES: [&str; 8] = ["en", "ru", "tr", "pt-BR", "zh-CN", "es-ES", "de", "fr"];
/// `LivestockAnimal.MaxAnimalNameLength`.
pub const MAX_ANIMAL_NAME_LENGTH: usize = 24;
/// `LivestockAnimal.MaxGeneration`.
pub const MAX_GENERATION: i32 = 20;

/// `LivestockNames.DataFile` (`JsonUtility.FromJson`; a missing array is null).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct NameFile {
    pub male: Option<Vec<String>>,
    pub female: Option<Vec<String>>,
    pub unisex: Option<Vec<String>>,
}

/// What naming reads from the install and the world.
pub trait NameEnv: Draws {
    /// `File.ReadAllText(streamingAssetsPath/file)` + `JsonUtility.FromJson<DataFile>`; Err = it threw.
    fn read_name_file(&mut self, file: &str) -> Result<NameFile, String>;
    /// `RandomUsernames.Get(i)`; Err = it threw.
    fn random_username(&mut self, i: i32) -> Result<String, String>;
    /// `Time.frameCount`.
    fn frame_count(&self) -> i32;
    /// `Translate.ValidateServerLanguage`.
    fn validate_server_language(&mut self, language: &str) -> String;
    /// `connection.language` of each `BasePlayer.activePlayerList` entry with a net connection, in order.
    fn active_player_languages(&mut self) -> Vec<String>;
    /// `Application.isLoadingSave`.
    fn is_loading_save(&self) -> bool;
}

/// `LivestockNames.Pack`.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Pack {
    pub male_only: Vec<String>,
    pub female_only: Vec<String>,
    pub unisex: Vec<String>,
    pub male_draw: Vec<String>,
    pub female_draw: Vec<String>,
    /// `Casing` is tr-TR's `TextInfo` (dotted capital I); every other shipped culture upper-cases plainly.
    pub turkish_casing: bool,
}

/// `LivestockNames` / `LivestockLocaleWeights` / `LivestockAnimal` statics.
#[derive(Debug, Clone, PartialEq)]
pub struct Names {
    pub packs: HashMap<String, Pack>,
    pub tally: [i32; 8],
    pub tallied_frame: i32,
    pub tallied_house: Option<String>,
    pub warned_locale: Option<String>,
    pub reported_long_names: HashSet<String>,
}

impl Default for Names {
    fn default() -> Self {
        Self {
            packs: HashMap::new(),
            tally: [0; 8],
            tallied_frame: -1,
            tallied_house: None,
            warned_locale: None,
            reported_long_names: HashSet::new(),
        }
    }
}

fn null_or_empty(s: Option<&str>) -> bool {
    s.is_none_or(str::is_empty)
}

/// port: Rust.Ai.Gen2.LivestockNames.Concat
fn concat(first: &[String], second: &[String]) -> Vec<String> {
    let mut v = Vec::with_capacity(first.len() + second.len());
    v.extend_from_slice(first);
    v.extend_from_slice(second);
    v
}

/// port: Rust.Ai.Gen2.LivestockNames.CasingFor — whether the culture is Turkish (an unknown one
/// falls back to the invariant culture).
fn casing_for(locale: &str) -> bool {
    // TODO(exact): CultureInfo.GetCultureInfo's accepted names (Mono's culture table); only tr cases differently.
    locale == "tr" || locale.starts_with("tr-")
}

/// port: Rust.Ai.Gen2.LivestockNames.Build
fn build(locale: &str, male: Option<Vec<String>>, female: Option<Vec<String>>, unisex: Option<Vec<String>>) -> Pack {
    let (male_only, female_only, unisex) = (male.unwrap_or_default(), female.unwrap_or_default(), unisex.unwrap_or_default());
    Pack {
        male_draw: concat(&male_only, &unisex),
        female_draw: concat(&female_only, &unisex),
        male_only,
        female_only,
        unisex,
        turkish_casing: casing_for(locale),
    }
}

/// port: Rust.Ai.Gen2.LivestockNames.CanName
fn can_name(pack: &Pack) -> bool {
    !pack.male_draw.is_empty() && !pack.female_draw.is_empty()
}

/// port: Rust.Ai.Gen2.LivestockNames.FlatPool
fn flat_pool(env: &mut impl NameEnv) -> Pack {
    let mut names = Vec::with_capacity(1000);
    for i in 0..1000 {
        match env.random_username(i) {
            Ok(n) => names.push(n),
            Err(_) => return build("en", None, None, None),
        }
    }
    build("en", Some(names.clone()), Some(names), None)
}

/// port: Rust.Ai.Gen2.LivestockNames.ReadPack
fn read_pack(env: &mut impl NameEnv, locale: &str) -> Pack {
    let file = if locale == "en" { "LivestockNames.json".to_string() } else { format!("LivestockNames.{locale}.json") };
    match env.read_name_file(&file) {
        Ok(d) => {
            let pack = build(locale, d.male, d.female, d.unisex);
            if locale == "en" && !can_name(&pack) {
                return flat_pool(env);
            }
            pack
        }
        Err(_) if locale != "en" => build(locale, None, None, None),
        Err(_) => flat_pool(env),
    }
}

impl Names {
    /// port: Rust.Ai.Gen2.LivestockNames.PackFor
    pub fn pack_for(&mut self, env: &mut impl NameEnv, locale: Option<&str>) -> &Pack {
        let locale = match locale {
            Some(l) if !l.is_empty() => l,
            _ => "en",
        };
        if !self.packs.contains_key(locale) {
            let p = read_pack(env, locale);
            self.packs.insert(locale.to_string(), p);
        }
        &self.packs[locale]
    }

    /// port: Rust.Ai.Gen2.LivestockNames.PoolFor(Boolean,String)
    pub fn pool_for(&mut self, env: &mut impl NameEnv, male: bool, locale: Option<&str>) -> Vec<String> {
        let p = self.pack_for(env, locale);
        if male { p.male_draw.clone() } else { p.female_draw.clone() }
    }

    /// port: Rust.Ai.Gen2.LivestockNames.HasPack
    pub fn has_pack(&mut self, env: &mut impl NameEnv, locale: &str) -> bool {
        can_name(self.pack_for(env, Some(locale)))
    }

    /// port: Rust.Ai.Gen2.LivestockNames.Capitalise
    pub fn capitalise(&mut self, env: &mut impl NameEnv, name: &str, locale: Option<&str>) -> String {
        let mut chars = name.chars();
        let Some(first) = chars.next() else { return name.to_string() };
        let turkish = self.pack_for(env, locale).turkish_casing;
        let upper = if turkish && first == 'i' {
            '\u{130}'
        } else {
            // TextInfo.ToUpper(char) maps one UTF-16 unit to one: multi-char upper cases stay as they are.
            let mut u = first.to_uppercase();
            match (u.next(), u.next()) {
                (Some(c), None) if c.len_utf16() == 1 && first.len_utf16() == 1 => c,
                _ => first,
            }
        };
        let mut out = String::with_capacity(name.len() + 1);
        out.push(upper);
        out.push_str(chars.as_str());
        out
    }

    /// port: Rust.Ai.Gen2.LivestockLocaleWeights.IndexOfLocale
    pub fn index_of_locale(&mut self, env: &mut impl NameEnv, locale: &str) -> i32 {
        for (i, l) in SHIPPED_LOCALES.iter().enumerate() {
            if *l == locale {
                return if self.has_pack(env, locale) { i as i32 } else { -1 };
            }
        }
        -1
    }

    /// port: Rust.Ai.Gen2.LivestockLocaleWeights.Add
    fn add(&mut self, env: &mut impl NameEnv, into: &mut [i32; 8], locale: &str, weight: i32) -> i32 {
        if weight <= 0 {
            return 0;
        }
        let mut i = self.index_of_locale(env, locale);
        if i < 0 {
            i = self.index_of_locale(env, "en");
        }
        if i < 0 {
            return 0;
        }
        into[i as usize] += weight;
        weight
    }

    /// port: Rust.Ai.Gen2.LivestockLocaleWeights.Count
    pub fn count(&mut self, env: &mut impl NameEnv, cv: &Convars, into: &mut [i32; 8], house: &str) -> i32 {
        into.fill(0);
        let mut n = self.add(env, into, house, cv.baseline_name_weight.max(0));
        for lang in env.active_player_languages() {
            let mut locale = env.validate_server_language(&lang);
            if self.index_of_locale(env, &locale) < 0 {
                locale = house.to_string();
            }
            n += self.add(env, into, &locale, 1);
        }
        n
    }

    /// port: Rust.Ai.Gen2.LivestockLocaleWeights.HouseLocale
    pub fn house_locale(&mut self, env: &mut impl NameEnv, cv: &Convars) -> String {
        if !cv.locale_names {
            return "en".into();
        }
        let text = env.validate_server_language(&cv.namelocale);
        if text != cv.namelocale && self.warned_locale.as_deref() != Some(cv.namelocale.as_str()) {
            self.warned_locale = Some(cv.namelocale.clone());
        }
        text
    }

    /// port: Rust.Ai.Gen2.LivestockLocaleWeights.Drawable
    fn drawable(&mut self, env: &mut impl NameEnv, house: &str) -> String {
        if self.index_of_locale(env, house) < 0 { "en".into() } else { house.to_string() }
    }

    /// port: Rust.Ai.Gen2.LivestockLocaleWeights.PickFrom
    pub fn pick_from(&mut self, env: &mut impl NameEnv, weights: &[i32], house: &str) -> String {
        let n = weights.len().min(SHIPPED_LOCALES.len());
        let total: i32 = weights[..n].iter().sum();
        if total <= 0 {
            return self.drawable(env, house);
        }
        let mut r = env.draw_int("LivestockLocaleWeights.PickFrom", 0, total);
        for (j, w) in weights[..n].iter().enumerate() {
            r -= w;
            if r < 0 {
                return SHIPPED_LOCALES[j].into();
            }
        }
        self.drawable(env, house)
    }

    /// port: Rust.Ai.Gen2.LivestockLocaleWeights.Roll
    pub fn roll_locale(&mut self, env: &mut impl NameEnv, cv: &Convars) -> String {
        if !cv.locale_names {
            return "en".into();
        }
        let house = self.house_locale(env, cv);
        if self.tallied_frame != env.frame_count() || self.tallied_house.as_deref() != Some(house.as_str()) {
            let mut t = self.tally;
            self.count(env, cv, &mut t, &house);
            self.tally = t;
            self.tallied_frame = env.frame_count();
            self.tallied_house = Some(house.clone());
        }
        let t = self.tally;
        self.pick_from(env, &t, &house)
    }

    /// port: Rust.Ai.Gen2.LivestockAnimal.DrawFrom
    pub fn draw_from(&mut self, env: &mut impl NameEnv, male: bool, locale: &str) -> String {
        let pool = self.pool_for(env, male, Some(locale));
        if pool.is_empty() {
            return String::new();
        }
        let v = &pool[env.draw_int("LivestockAnimal.DrawFrom", 0, pool.len() as i32) as usize];
        if v.is_empty() {
            return String::new();
        }
        let v = self.capitalise(env, v, Some(locale));
        if utf16_len(&v) <= MAX_ANIMAL_NAME_LENGTH { v } else { utf16_prefix(&v, MAX_ANIMAL_NAME_LENGTH) }
    }

    /// port: Rust.Ai.Gen2.LivestockAnimal.RollAnimalName(Boolean,String&) — (name, locale).
    pub fn roll_animal_name(&mut self, env: &mut impl NameEnv, cv: &Convars, male: bool) -> (String, String) {
        if env.draw_value("LivestockAnimal.RollAnimalName") < cv.dev_name_chance && self.has_pack(env, "devs") {
            return (self.draw_from(env, male, "devs"), "devs".into());
        }
        let locale = self.roll_locale(env, cv);
        (self.draw_from(env, male, &locale), locale)
    }

    /// port: Rust.Ai.Gen2.LivestockAnimal.ReportTooLong (the warning is logged once per name).
    pub fn report_too_long(&mut self, name: &str) -> bool {
        self.reported_long_names.insert(name.to_string())
    }
}

pub(crate) fn utf16_len(s: &str) -> usize {
    s.encode_utf16().count()
}

/// `Substring(0, n)` in UTF-16 units (a split surrogate pair becomes U+FFFD).
fn utf16_prefix(s: &str, n: usize) -> String {
    String::from_utf16_lossy(&s.encode_utf16().take(n).collect::<Vec<_>>())
}

/// `LivestockAnimal`'s dynasty fields.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Lineage {
    pub generation: i32,
    pub name_locale: Option<String>,
    pub line_stem: Option<String>,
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
