//! LivestockAnimal life cycle, genome, names and specials: cases from the decompile.

use rsf_ai::livestock::genome::{self, Allele};
use rsf_ai::livestock::lineage as names;
use rsf_ai::livestock::names::{NameEnv, NameFile, Names};
use rsf_ai::livestock::specials::{Special, SpecialTable, Specials};
use rsf_ai::livestock::sync::SyncQueue;
use rsf_ai::livestock::{ConditionEnv, Convars, Gene, LifeEnv, Livestock, LivestockEnv, Population, SexForm, life::Statics};
use rsf_ai::math::V3;
use rsf_ai::rng::Draws;

#[derive(Default)]
struct Env {
    t: f32,
    draws: Vec<f32>,
    ints: Vec<i32>,
    synced: Vec<u8>,
    timers: Vec<(i32, f32)>,
    health: f32,
    died: Vec<Option<f32>>,
    dropped: usize,
    population_spawn: bool,
    files: Vec<(String, NameFile)>,
}

impl Draws for Env {
    fn draw_value(&mut self, _s: &'static str) -> f32 {
        self.draws.remove(0)
    }
    fn draw_range(&mut self, _s: &'static str, min: f32, max: f32) -> f32 {
        let t = self.draws.remove(0);
        (1.0 - t) * max + t * min
    }
    fn draw_int(&mut self, _s: &'static str, min: i32, _max: i32) -> i32 {
        if self.ints.is_empty() { min } else { self.ints.remove(0) }
    }
}

impl SyncQueue for Env {
    fn queue_sync_var(&mut self, id: u8) {
        self.synced.push(id);
    }
}

impl LivestockEnv for Env {
    fn time(&self) -> f32 {
        self.t
    }
    fn has_flag(&self, _f: u32) -> bool {
        false
    }
    fn set_flag_networked(&mut self, _f: u32, _v: bool) {}
    fn is_night(&self) -> bool {
        false
    }
    fn entity_exists(&mut self, _id: u64) -> bool {
        true
    }
    fn entity_position(&mut self, _id: u64) -> Option<V3> {
        None
    }
    fn is_destroyed(&mut self, _id: u64) -> bool {
        false
    }
    fn is_dead(&mut self, _id: u64) -> bool {
        false
    }
    fn own_is_dead(&mut self) -> bool {
        false
    }
    fn own_position(&mut self) -> V3 {
        [1.0, 2.0, 3.0]
    }
    fn player_dead_sleeping_or_destroyed(&mut self, _id: u64) -> bool {
        false
    }
    fn own_id(&self) -> u64 {
        7
    }
}

impl NameEnv for Env {
    fn read_name_file(&mut self, file: &str) -> Result<NameFile, String> {
        self.files.iter().find(|f| f.0 == file).map(|f| f.1.clone()).ok_or_else(|| "missing".into())
    }
    fn random_username(&mut self, i: i32) -> Result<String, String> {
        Ok(format!("user{i}"))
    }
    fn frame_count(&self) -> i32 {
        1
    }
    fn validate_server_language(&mut self, l: &str) -> String {
        l.to_string()
    }
    fn active_player_languages(&mut self) -> Vec<String> {
        Vec::new()
    }
    fn is_loading_save(&self) -> bool {
        false
    }
}

impl ConditionEnv for Env {
    fn max_health(&mut self) -> f32 {
        100.0
    }
    fn health(&mut self) -> f32 {
        self.health
    }
    fn set_health(&mut self, v: f32) {
        self.health = v;
    }
    fn die(&mut self, hunger: Option<f32>) {
        self.died.push(hunger);
    }
}

impl LifeEnv for Env {
    fn log_combat(&mut self, _l: i32, _m: &str) {}
    fn start_timer(&mut self, id: i32, s: f32) {
        self.timers.push((id, s));
    }
    fn stop_timer(&mut self, _id: i32) {}
    fn is_population_spawn(&mut self) -> bool {
        self.population_spawn
    }
    fn has_adult_form(&mut self) -> bool {
        false
    }
    fn grow_into_adult(&mut self) -> bool {
        false
    }
    fn set_gait_penalty(&mut self, _v: i32) {}
    fn set_roam_home_radius_scale(&mut self, _v: f32) {}
    fn dung_spawn_point(&mut self) -> Option<V3> {
        None
    }
    fn draw_inside_unit_sphere(&mut self, _s: &'static str) -> V3 {
        [0.0; 3]
    }
    fn draw_rotation_uniform(&mut self, _s: &'static str) -> [f32; 4] {
        [0.0, 0.0, 0.0, 1.0]
    }
    fn create_dung(&mut self, _o: &str) -> bool {
        true
    }
    fn drop_dung(&mut self, _p: V3, _v: V3, _r: [f32; 4]) {
        self.dropped += 1;
    }
    fn record_dung(&mut self, _p: V3) {}
    fn categorize(&mut self) -> String {
        "cow".into()
    }
}

fn pack(male: &[&str], female: &[&str]) -> NameFile {
    let v = |a: &[&str]| Some(a.iter().map(|s| s.to_string()).collect());
    NameFile { male: v(male), female: v(female), unisex: None }
}

#[test]
fn genome_bits() {
    let g = genome::with_pair(0, Gene::Yield, Allele::Good, Allele::Bad);
    assert_eq!(g, (3 << 8) | (1 << 10));
    assert_eq!(genome::expressed(g, Gene::Yield), Allele::Good);
    assert_eq!(genome::carried(g, Gene::Yield), Allele::Bad);
    assert_eq!(genome::get_allele(g, Gene::Dung, 0), Allele::Ok);
    let m = genome::with_markers(g, 3, 3);
    assert!(genome::is_inbred(m));
    assert_eq!(genome::get_marker(m, 1), 3);
    assert!(!genome::is_inbred(0));
    // Equal (zero) markers are inbred: t = 1 * 0.5 → 1. Distinct: Lerp(1, 1.6, 1).
    assert_eq!(genome::gene_scale_of(g, Gene::Yield, &Convars::default()), 1.0);
    let outbred = genome::with_markers(g, 1, 2);
    assert_eq!(genome::gene_scale_of(outbred, Gene::Yield, &Convars::default()), 1.6);
}

#[test]
fn roll_allele_thresholds() {
    let cv = Convars::default();
    let mut e = Env { draws: vec![0.1, 0.5, 0.75], ..Default::default() };
    assert_eq!(genome::roll_allele(&mut e, &cv), Allele::Good);
    assert_eq!(genome::roll_allele(&mut e, &cv), Allele::Ok);
    assert_eq!(genome::roll_allele(&mut e, &cv), Allele::Bad);
}

#[test]
fn dynasty_names() {
    assert_eq!(names::ordinal(3), "3rd");
    assert_eq!(names::ordinal(12), "12th");
    assert_eq!(names::ordinal(21), "21st");
    assert_eq!(names::dynasty_name(Some("Bess"), 2).as_deref(), Some("Bess Junior"));
    assert_eq!(names::dynasty_name(Some("Bess"), 4).as_deref(), Some("Bess the 4th"));
    let mut a = Livestock { animal_name: Some("Bess the 4th".into()), ..Default::default() };
    a.lineage.generation = 4;
    assert_eq!(a.lineage_stem().as_deref(), Some("Bess"));
}

#[test]
fn inherit_name_marks_parent() {
    let mut e = Env::default();
    let mut names = Names::default();
    let mut mother = Livestock { animal_name: Some("Daisy".into()), ..Default::default() };
    let mut calf = Livestock::default();
    assert!(calf.try_inherit_name(&mut e, &mut names, &Convars::default(), Some(&mut mother)));
    assert_eq!(calf.animal_name.as_deref(), Some("Daisy Junior"));
    assert_eq!(calf.lineage.generation, 2);
    assert!(mother.lineage.heir_named);
    assert_eq!(e.synced, vec![2]);
}

#[test]
fn draw_name_capitalises_and_locale_rolls_house() {
    let mut e = Env { files: vec![("LivestockNames.json".into(), pack(&["bob"], &["ann"]))], ..Default::default() };
    let mut n = Names::default();
    // tally: en weight 5 only, so PickFrom's Range(0, 5) lands on en.
    assert_eq!(n.roll_locale(&mut e, &Convars::default()), "en");
    assert_eq!(n.draw_from(&mut e, true, "en"), "Bob");
    assert_eq!(n.index_of_locale(&mut e, "de"), -1);
}

#[test]
fn server_init_rolls_in_order() {
    let mut e = Env {
        files: vec![("LivestockNames.json".into(), pack(&["bob"], &["ann"]))],
        // IsMale, 10 alleles, dev-name roll, sleep fraction, curious (dung/age timers off)
        draws: vec![0.9, 0.5, 0.5, 0.5, 0.5, 0.5, 0.5, 0.5, 0.5, 0.5, 0.5, 0.5, 0.25, 0.1],
        ints: vec![2, 5],
        health: 100.0,
        ..Default::default()
    };
    let mut a = Livestock { species: Some(1), ..Default::default() };
    let (mut pop, mut names, mut sp) = (Population::default(), Names::default(), Specials::default());
    a.server_init(&mut e, Statics { population: &mut pop, names: &mut names, specials: &mut sp }, &Convars::default());
    assert!(!a.is_male);
    assert_eq!(pop.of(Some(1)), 1);
    assert_eq!(genome::get_marker(a.genes, 0), 2);
    assert_eq!(genome::get_marker(a.genes, 1), 5);
    assert_eq!(a.animal_name.as_deref(), Some("Ann"));
    assert_eq!(a.life.sleep_fraction, 0.25);
    assert!(a.is_curious);
    assert_eq!(a.home_position, [1.0, 2.0, 3.0]);
    assert!(e.draws.is_empty());
}

#[test]
fn special_fits_and_grants() {
    let s = Special {
        name: Some("Goldie".into()),
        species: None,
        sex: SexForm::Female,
        genes: Some(vec![Some(genome_force())]),
        allow_bad_genes: false,
        weight: 1.0,
    };
    let mut sp = Specials { table: Some(SpecialTable { entries: Some(vec![Some(s.clone())]) }), ..Default::default() };
    let mut a = Livestock::default();
    assert!(a.fits(Some(&s)));
    let mut e = Env { population_spawn: true, draws: vec![0.001, 0.5], ints: vec![4, 4, 0], ..Default::default() };
    a.try_grant_special(&mut e, &mut Names::default(), &mut sp, &Convars::default());
    assert_eq!(a.animal_name.as_deref(), Some("Goldie"));
    assert_eq!(sp.living.get("Goldie"), Some(&7));
    assert!(sp.discovered.contains("Goldie"));
    // Equal markers re-roll: (4 + 1 + 0) % 16.
    assert_eq!(genome::get_marker(a.genes, 1), 5);
    assert_eq!(genome::expressed(a.genes, Gene::Yield), Allele::Good);
}

fn genome_force() -> rsf_ai::livestock::specials::ForcedGene {
    rsf_ai::livestock::specials::ForcedGene { gene: Gene::Yield, first: Allele::Good, second: Allele::Good }
}

#[test]
fn condition_moves_and_dung_drops() {
    let cv = Convars::default();
    let mut a = Livestock { needs: vec![1.0, 1.0, 1.0], ..Default::default() };
    let mut e = Env { health: 50.0, ..Default::default() };
    // Target 1 (content), rise 100/3600 per s: 60 s = 1.67 hp, under the 5 hp step: unsent.
    a.tick_condition(&mut e, &cv, 60.0);
    assert_eq!(e.health, 50.0);
    assert!((a.life.condition_unsent_health - 1.6666666).abs() < 1e-4);
    a.params.has_dung_item = true;
    a.params.dung_interval = 100.0;
    a.acquaintances = Some(vec![rsf_ai::livestock::Acquaintance { user_id: 1, seconds: 400.0 }]);
    e.draws = vec![0.5, 0.5, 0.5, 0.5];
    assert!(a.try_drop_dung(&mut e, &cv));
    assert_eq!(e.dropped, 1);
    assert_eq!(e.timers.len(), 1);
}
