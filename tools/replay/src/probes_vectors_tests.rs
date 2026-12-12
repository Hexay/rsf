use super::*;

fn field(key: &str, ty: &str, item: Option<&str>, flags: &str) -> Field {
    Field {
        key: key.into(),
        name: key.split("::").nth(1).unwrap_or_default().into(),
        ty: ty.into(),
        item: item.map(Into::into),
        is_static: flags.contains('S'),
        entity: flags.contains('E'),
        edge: flags.contains('>'),
        simple: flags.contains('s'),
        bases: Vec::new(),
    }
}

fn method(name: &str, rng: bool) -> Method {
    let mut r = std::collections::BTreeMap::new();
    if rng {
        r.insert("UnityEngine.Random.Range".into(), 1);
    }
    Method { key: format!("{name}()"), name: name.into(), status: "ported".into(), rng: r, convars: vec!["decay.upkeep".into()], writes: Vec::new(), externals: Vec::new(), stop: None }
}

#[test]
fn facepunch_invoke_callee_sets_invokes() {
    let mut m = method("GrowableEntity.SetGrowing", false);
    m.externals = vec!["UnityEngine.Mathf.Max".into()];
    let mut p = Packet { build: "1".into(), methods: vec![m], convars: Vec::new(), fields: Vec::new(), written: Vec::new() };
    assert!(!keys(&p, &Excludes::parse(""), "GrowableEntity").invokes);
    p.methods[0].externals.push("FacepunchBehaviour.CancelInvoke".into());
    assert!(keys(&p, &Excludes::parse(""), "GrowableEntity").invokes);
}

#[test]
fn transform_point_records_position_and_scale() {
    let mut m = method("TreeEntity.TryAddTreeAddition", false);
    m.externals = vec!["UnityEngine.Transform.get_rotation".into()];
    let mut p = Packet { build: "1".into(), methods: vec![m], convars: Vec::new(), fields: Vec::new(), written: Vec::new() };
    assert!(!keys(&p, &Excludes::parse(""), "TreeEntity").state.contains("transform.localScale"));
    p.methods[0].externals.push("UnityEngine.Transform.TransformPoint".into());
    let k = keys(&p, &Excludes::parse(""), "TreeEntity");
    assert!(k.state.contains("transform.position") && k.state.contains("transform.localScale"));
}

#[test]
fn held_type_writes_take_their_entity_path() {
    let mut m = method("CH47HelicopterAIController.OnSpawnedHuman", false);
    m.writes = vec!["AIBrainSenses::ignoreTutorialPlayers".into(), "Other::x".into()];
    let p = Packet { build: "1".into(), methods: vec![m], convars: Vec::new(), fields: Vec::new(), written: Vec::new() };
    let k = keys(&p, &Excludes::parse(""), "CH47HelicopterAIController");
    assert_eq!(k.state, BTreeSet::from(["Brain.Senses.ignoreTutorialPlayers".to_string()]));
}

#[test]
fn held_class_fields_read_through_a_base_are_state() {
    let mut prefab = field("TreeEntity::treeAdditionPrefab", "GameObjectRef", None, "E");
    prefab.bases = vec!["ResourceRef`1".into()];
    let fields = vec![prefab, field("ResourceRef`1::guid", "System.String", None, "s"), field("Other::guid", "System.String", None, "s")];
    let p = Packet { build: "1".into(), methods: vec![method("TreeEntity.TryAddTreeAddition", true)], convars: Vec::new(), fields, written: Vec::new() };
    let k = keys(&p, &Excludes::parse(""), "TreeEntity");
    assert_eq!(k.state, BTreeSet::from(["treeAdditionPrefab.guid".to_string()]));
    let ex = Excludes::parse("state: TreeEntity::treeAdditionPrefab");
    assert!(keys(&p, &ex, "TreeEntity").state.is_empty());
}

#[test]
fn regen_args_reproduce_the_call() {
    let fns = vec!["A.B".to_string(), "C.D".to_string()];
    assert_eq!(regen_args(&fns, 200, None, None, false), "--fns A.B,C.D");
    assert_eq!(regen_args(&fns, 50, Some(3), Some("{ prefab = \"p\" }"), false), "--fns A.B,C.D --cap 50 --max 3 --when '{ prefab = \"p\" }'");
    assert_eq!(regen_args(&fns, 4, Some(24), None, true), "--fns A.B,C.D --wide --cap 4 --max 24");
}

#[test]
fn component_this_fields_are_node_state() {
    let mut m = method("HelicopterTurret.TurretThink", false);
    m.writes = vec!["HelicopterTurret::lastFireTime".into(), "PatrolHelicopter::spotlightTarget".into(), "Other::x".into()];
    let p = Packet {
        build: "1".into(),
        methods: vec![m],
        convars: Vec::new(),
        fields: vec![
            field("HelicopterTurret::_heliAI", "PatrolHelicopterAI", None, ""),
            field("HelicopterTurret::_target", "BaseCombatEntity", None, ">s"),
            field("HelicopterTurret::left", "System.Boolean", None, "s"),
            field("PatrolHelicopterAI::helicopterBase", "PatrolHelicopter", None, ">s"),
            field("PatrolHelicopter::bulletDamage", "System.Single", None, "Es"),
            field("HitInfo::HitBone", "System.UInt32", None, "s"),
        ],
        written: Vec::new(),
    };
    let k = keys(&p, &Excludes::parse(""), "HelicopterTurret");
    let set = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<BTreeSet<_>>();
    assert_eq!(k.state, set(&["_target", "bulletDamage", "helicopterBase", "lastFireTime", "left", "spotlightTarget"]));
    assert_eq!(k.graph, set(&["_heliAI", "_target", "helicopterBase"]));
    // an entity `this` keeps the old rules: no parts
    assert_eq!(keys(&p, &Excludes::parse(""), "PatrolHelicopter").graph, set(&[]));
}

#[test]
fn keys_split_state_graph_statics() {
    let p = Packet {
        build: "1".into(),
        methods: vec![method("MiningQuarry.EngineSwitch", false), method("BaseEntity.CancelInvoke", true)],
        convars: vec![Convar { name: "decay.upkeep".into(), kind: "var".into(), member: "ConVar.Decay::upkeep".into() }],
        fields: vec![
            field("MiningQuarry::pendingWork", "System.Single", None, "Es"),
            field("BaseEntity::flags", "BaseEntity/Flags", None, "Esv"),
            field("AutoTurret::target", "BaseCombatEntity", None, "E>sv"),
            field("BaseNetworkable::parentEntity", "EntityRef", None, "E>sv"),
            field("BaseNetworkable::children", "System.Collections.Generic.List`1", Some("BaseEntity"), "E>sv"),
            field("MiningQuarry::engineSwitchPrefab", "MiningQuarry/ChildPrefab", None, "E"),
            field("MiningQuarry/ChildPrefab::instance", "BaseEntity", None, ">sv"),
            field("CCTV_RC::yaw", "UnityEngine.Transform", None, "E"),
            field("ConVar.Server::netcachesize", "System.Int32", None, "Ss"),
            field("BaseNetworkable::serverEntities", "BaseNetworkable/EntityRealm", None, "SE"),
            field("BaseNetworkable::isSpawned", "System.Boolean", None, "Es"),
        ],
        written: Vec::new(),
    };
    let ex = Excludes::parse("BaseNetworkable::isSpawned # why\nstate: BaseNetworkable::children\nstate: BaseNetworkable::parentEntity\n");
    let k = keys(&p, &ex, "MiningQuarry");
    let set = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<BTreeSet<_>>();
    assert_eq!(k.state, set(&["flags", "pendingWork", "target"]));
    assert_eq!(k.graph, set(&["children", "engineSwitchPrefab.instance", "parentEntity.uid", "target"]));
    assert_eq!(k.statics, set(&["ConVar.Decay.upkeep", "ConVar.Server.netcachesize"]));
    assert!(k.rng && k.invokes);
}

#[test]
fn static_entity_lists_are_roots() {
    let p = Packet {
        build: "1".into(),
        methods: vec![method("SamSite.TargetScan", false)],
        convars: Vec::new(),
        fields: vec![
            field("MLRSRocket::serverList", "System.Collections.Generic.HashSet`1", Some("MLRSRocket"), "S>s"),
            field("SamSite/ISamSiteTarget::serverList", "System.Collections.Generic.List`1", Some("SamSite/ISamSiteTarget"), "S>s"),
            field("SamSite::autoreloaddelay", "System.Single", None, "Ss"),
            field("SamSite::mostRecentTargetType", "SamSite/SamTargetType", None, "E"),
            field("SamSite/SamTargetType::timeBetweenBursts", "System.Single", None, "s"),
            field("BaseEntity::flags", "BaseEntity/Flags", None, "Esv"),
        ],
        written: vec![field("BaseEntity::creatorEntity", "BaseEntity", None, "E>s")],
    };
    let mut p = p;
    p.methods[0].writes = vec!["BaseEntity::creatorEntity".into()];
    let k = keys(&p, &Excludes::parse(""), "SamSite");
    let set = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<BTreeSet<_>>();
    assert_eq!(k.roots, set(&["MLRSRocket.serverList", "SamSite+ISamSiteTarget.serverList"]));
    assert_eq!(k.statics, set(&["SamSite.autoreloaddelay"]));
    assert_eq!(k.state, set(&["creatorEntity", "flags", "mostRecentTargetType.timeBetweenBursts"]));
    assert_eq!(k.graph, set(&["creatorEntity"]));
}

#[test]
fn probe_toml_parses()-> Result<(), toml::de::Error> {
    let k = Keys { state: ["a".to_string()].into(), rng: true, ..Default::default() };
    let t: toml::Value = toml::from_str(&probe("A.B", &k, 200, None, Some("{ prefab = \"player.prefab\" }")))?;
    let p = &t["probe"][0];
    assert_eq!(p["fn"].as_str(), Some("A.B"));
    assert!(p.get("max").is_none());
    let maxed: toml::Value = toml::from_str(&probe("A.B", &k, 4, Some(24), None))?;
    assert_eq!(maxed["probe"][0]["max"].as_integer(), Some(24));
    assert_eq!(p["save"].as_bool(), Some(true));
    assert_eq!(p["ret"].as_bool(), Some(true));
    assert_eq!(p["state"][0].as_str(), Some("a"));
    assert!(p.get("graph").is_none());
    assert_eq!(p["when"]["prefab"].as_str(), Some("player.prefab"));
    Ok(())
}
