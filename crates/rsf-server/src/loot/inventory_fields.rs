//! `inventory.*` state paths of an entity's [`LootInventory`] for the vector harness and watch
//! (`watch::Field`, vanilla names). Items are set by `itemList` index; the harness gives them no
//! uid; rsf-io's liquid mirror follows slot 0 (`io::liquid::mirror`).

use bevy_ecs::prelude::{Entity, World};
use serde_json::Value;

use super::LootInventory;
use crate::item::Item;
use crate::probe::{V, inventory};
use crate::truth::ItemDefinitions;
use crate::vector::FromValue;
use crate::watch::Field;

fn items(w: &World, e: Entity) -> Option<&[Item]> {
    w.get::<LootInventory>(e).map(|i| i.0.items.as_slice())
}

fn list(w: &World, e: Entity, f: impl Fn(&World, &Item) -> Value) -> Option<V> {
    Some(V::Json(Value::Array(items(w, e)?.iter().map(|i| f(w, i)).collect())))
}

fn array(v: &Value) -> Result<&Vec<Value>, String> {
    v.as_array().ok_or_else(|| format!("not a list: {v}"))
}

/// `itemList` resized to `n` (new items: no definition yet) and `f` applied per index.
fn set_each(w: &mut World, e: Entity, n: usize, mut f: impl FnMut(&ItemDefinitions, usize, &mut Item) -> Result<(), String>) -> Result<(), String> {
    let LootInventory(mut c) = w.entity_mut(e).take::<LootInventory>().ok_or("no inventory")?;
    let blank = crate::truth::ItemDefinition::default();
    c.items.resize_with(n, || Item::new(0, &blank, 0, 0));
    let defs = w.resource::<ItemDefinitions>();
    let r = c.items.iter_mut().enumerate().try_for_each(|(k, i)| {
        i.position = k as i32;
        f(defs, k, i)
    });
    w.entity_mut(e).insert(LootInventory(c));
    crate::io::liquid::mirror(w, e);
    r
}

fn short(w: &World, i: &Item) -> Value {
    w.resource::<ItemDefinitions>().get(i.itemid).map_or(Value::Null, |d| Value::String(d.shortname.clone()))
}

inventory::submit! {
    Field {
        path: "inventory.itemList.*.info.shortname",
        read: |w, e| list(w, e, short),
        set: Some(|w, e, v| {
            let names = array(v)?.clone();
            set_each(w, e, names.len(), |defs, k, i| {
                let name = names[k].as_str().ok_or("not a shortname")?;
                let d = defs.by_name(name).ok_or_else(|| format!("no item {name}"))?;
                let amount = i.amount;
                *i = Item { position: i.position, ..Item::new(0, d, amount, 0) };
                Ok(())
            })
        }),
    }
}

inventory::submit! {
    Field {
        path: "inventory.itemList.*.amount",
        read: |w, e| list(w, e, |_, i| Value::from(i.amount)),
        set: Some(|w, e, v| {
            let amounts = array(v)?.clone();
            set_each(w, e, amounts.len(), |_, k, i| {
                i.amount = amounts[k].as_i64().ok_or("not an amount")? as i32;
                Ok(())
            })
        }),
    }
}

// read-only: the definition's, written with the shortname
inventory::submit! {
    Field {
        path: "inventory.itemList.*.info.itemType",
        read: |w, e| list(w, e, |w, i| w.resource::<ItemDefinitions>().get(i.itemid).map_or(Value::Null, |d| Value::from(d.item_type))),
        set: Some(|_, _, v| array(v).map(|_| ())),
    }
}

inventory::submit! {
    Field {
        path: "inventory.capacity",
        read: |w, e| w.get::<LootInventory>(e).map(|i| V::Int(i.0.capacity.into())),
        set: Some(|w, e, v| {
            let n = i32::from_value(v).ok_or("not an int")?;
            w.get_mut::<LootInventory>(e).ok_or("no inventory")?.0.capacity = n;
            Ok(())
        }),
    }
}

inventory::submit! {
    Field {
        path: "inventory.allowedContents",
        read: |w, e| w.get::<LootInventory>(e).map(|i| V::Int(i.0.allowed_contents.into())),
        set: Some(|w, e, v| {
            let n = i32::from_value(v).ok_or("not an int")?;
            w.get_mut::<LootInventory>(e).ok_or("no inventory")?.0.allowed_contents = n;
            Ok(())
        }),
    }
}

inventory::submit! {
    Field {
        path: "inventory.uid",
        read: |w, e| w.get::<LootInventory>(e).map(|i| V::from(i.0.uid)),
        set: Some(|w, e, v| {
            let uid = u64::from_value(v).ok_or("not a uid")?;
            w.get_mut::<LootInventory>(e).ok_or("no inventory")?.0.uid = uid;
            Ok(())
        }),
    }
}

// read-only: a `LootInventory` is its entity's, on the server
inventory::submit! {
    Field {
        path: "inventory.entityOwner",
        read: |w, e| w.get::<LootInventory>(e).map(|_| V::ent(w, e)),
        set: None,
    }
}

inventory::submit! {
    Field {
        path: "inventory.isServer",
        read: |w, e| w.get::<LootInventory>(e).map(|_| V::Bool(true)),
        set: None,
    }
}

inventory::submit! {
    Field {
        path: "inventory.maxStackSize",
        read: |w, e| w.get::<LootInventory>(e).map(|i| V::Int(i.0.max_stack_size.into())),
        set: Some(|w, e, v| {
            let n = v.as_i64().ok_or("not an int")? as i32;
            w.get_mut::<LootInventory>(e).ok_or("no inventory")?.0.max_stack_size = n;
            Ok(())
        }),
    }
}
