use super::{ItemDefs, MeleeDef, entity_guid, item_def, melee_def};
use crate::localization::Phrases;
use crate::object::Value;
use crate::tests::TestResult;
use crate::{Library, Resolver, catalog, install};
use std::collections::BTreeMap;

fn map(fields: &[(&str, Value<'static>)]) -> Value<'static> {
    Value::Map(
        fields
            .iter()
            .map(|(k, v)| (k.to_string(), v.clone()))
            .collect::<BTreeMap<_, _>>(),
    )
}

fn phrase(english: &str) -> Value<'static> {
    map(&[
        ("legacyEnglish", Value::Str(english.into())),
        ("token", Value::Str("rock".into())),
    ])
}

#[test]
fn item_definition_fields() -> TestResult {
    let v = map(&[
        ("itemid", Value::Int(963906841)),
        ("shortname", Value::Str("rock".into())),
        ("displayName", phrase("Rock")),
        ("category", Value::Int(5)),
        ("stackable", Value::Int(1)),
    ]);
    let item = item_def(&v, &Phrases::default()).ok_or("no item")?;
    assert_eq!(
        (
            item.itemid,
            item.shortname.as_str(),
            item.display_name.as_str()
        ),
        (963906841, "rock", "Rock")
    );
    assert_eq!((item.category, item.stackable), (5, 1));
    assert!(item.held_prefab.is_none() && item.melee.is_none());

    let mut phrases = Phrases::default();
    phrases.extend_from_json("\u{feff}{\"rock\": \"Big Rock\", \"n\": 3}")?;
    assert_eq!(phrases.len(), 1);
    let item = item_def(&v, &phrases).ok_or("no item")?;
    assert_eq!(item.display_name, "Big Rock");
    Ok(())
}

#[test]
fn negative_itemid_and_missing_fields() -> TestResult {
    let v = map(&[
        ("itemid", Value::Int(-2073432256)),
        ("shortname", Value::Str("knife.skinning".into())),
        ("category", Value::Int(0)),
        ("stackable", Value::Int(1)),
    ]);
    let none = Phrases::default();
    let item = item_def(&v, &none).ok_or("no item")?;
    assert_eq!((item.itemid, item.display_name.as_str()), (-2073432256, ""));
    assert!(item_def(&map(&[("itemid", Value::Int(1))]), &none).is_none());
    Ok(())
}

#[test]
fn melee_needs_all_three_fields() {
    let v = map(&[
        ("repeatDelay", Value::Float(0.7f32 as f64)),
        ("maxDistance", Value::Float(1.5)),
        ("attackRadius", Value::Float(0.3f32 as f64)),
    ]);
    assert_eq!(
        melee_def(&v),
        Some(MeleeDef {
            repeat_delay: 0.7,
            max_distance: 1.5,
            attack_radius: 0.3,
        })
    );
    let gun = map(&[("repeatDelay", Value::Float(0.1))]);
    assert_eq!(melee_def(&gun), None);
}

#[test]
fn entity_prefab_guid() {
    let with = |g: &str| map(&[("entityPrefab", map(&[("guid", Value::Str(g.into()))]))]);
    assert_eq!(entity_guid(&with("4a1b")), Some("4a1b"));
    assert_eq!(entity_guid(&with("")), None);
}

#[test]
#[ignore = "needs the Rust client install"]
fn rock_from_install() -> TestResult {
    let dir = install::client_bundles().ok_or("no client install")?;
    let lib = Library::open_dir(&dir)?;
    let res = Resolver::new(&lib);
    let cat = catalog::build(&res);
    let items = ItemDefs::load(&res, &cat)?;
    let rock = items.get(963906841).ok_or("no rock")?;
    assert_eq!(
        (rock.shortname.as_str(), rock.display_name.as_str()),
        ("rock", "Rock")
    );
    assert_eq!(
        rock.held_prefab.as_deref(),
        Some("assets/prefabs/weapons/rock/rock.entity.prefab")
    );
    assert!(rock.melee.is_some());
    Ok(())
}
