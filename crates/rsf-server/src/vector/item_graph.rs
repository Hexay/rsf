//! The hand ports' item handles (`item::graph`) decoded from a vector's by-value item nodes
//! (`items`): the graph holds every recorded `Item` and `ItemContainer` (a ref is the node's index),
//! each item's definition from truth by its recorded `info`. A `&mut` receiver puts `this` back as
//! the observed by-value `this`. Unrecorded fields keep the graph's defaults.

use serde_json::{Map, Value};

use super::items::{self, CONTAINER, ITEM};
use super::{Cx, FromProbe, FromValue, ToWorld};
use crate::item::graph::item_move::MoveOpts;
use crate::item::graph::item_tree::DespawnVars;
use crate::item::graph::mods::ItemModKind;
use crate::item::graph::{ConditionDef, ContainerRef, GContainer, GDef, GItem, ItemGraph, ItemRef};
use crate::truth::ItemDefinitions;

/// A recorded field's value and its vanilla encoding.
trait Enc: FromValue {
    fn enc(&self) -> Value;
}

macro_rules! enc_plain {
    ($($t:ty),*) => {$(
        impl Enc for $t {
            fn enc(&self) -> Value {
                Value::from(*self)
            }
        }
    )*};
}
enc_plain!(bool, i32, u32, u64);

impl Enc for f32 {
    fn enc(&self) -> Value {
        Value::String(crate::probe::bits(*self))
    }
}

impl Enc for Option<String> {
    fn enc(&self) -> Value {
        self.clone().map_or(Value::Null, Value::String)
    }
}

/// One by-value class: (vanilla field, struct field) pairs, read in and written back the same way.
macro_rules! by_value {
    ($ty:ty, $from:ident, $to:ident, { $($key:literal => $f:ident : $t:ty),* $(,)? }) => {
        fn $from(n: &Map<String, Value>) -> $ty {
            let mut x = <$ty>::default();
            $(if let Some(v) = n.get($key).and_then(<$t as FromValue>::from_value) {
                x.$f = v;
            })*
            x
        }

        /// The fields `pre` recorded, as `x` holds them.
        fn $to(x: &$ty, pre: &Map<String, Value>) -> Map<String, Value> {
            let mut out = Map::new();
            $(if pre.contains_key($key) {
                out.insert($key.to_owned(), Enc::enc(&x.$f));
            })*
            out
        }
    };
}

by_value!(GItem, item_from, item_to, {
    "uid" => uid: u64, "info" => itemid: i32, "amount" => amount: i32, "position" => position: i32,
    "flags" => flags: i32, "dirty" => dirty: bool, "isServer" => is_server: bool, "skin" => skin: u64,
    "iconImageId" => icon_image_id: u32, "name" => name: Option<String>, "text" => text: Option<String>,
    "_condition" => condition: f32, "_maxCondition" => max_condition: f32, "fuel" => fuel: f32,
    "cookTimeLeft" => cook_time_left: f32, "radioactivity" => radioactivity: f32, "removeTime" => remove_time: f32,
});

by_value!(GContainer, container_from, container_to, {
    "uid" => uid: u64, "flags" => flags: i32, "allowedContents" => allowed_contents: i32, "capacity" => capacity: i32,
    "dirty" => dirty: bool, "temperature" => temperature: f32, "isServer" => is_server: bool,
    "maxStackSize" => max_stack_size: i32, "containerVolume" => container_volume: i32,
});

/// What truth knows of `itemid`'s definition. TODO(exact): world model mass, era, blueprint.
fn def(w: &bevy_ecs::world::World, itemid: i32) -> Option<GDef> {
    let d = w.resource::<ItemDefinitions>().get(itemid)?;
    let mods = super::item_mods::mods(w, d);
    let compost_bait_value = mods.iter().find_map(|m| match m.kind {
        ItemModKind::Compostable { bait_value, .. } => Some(bait_value),
        _ => None,
    });
    Some(GDef {
        occupy_slots: d.occupy_slots,
        volume: d.volume,
        world_model: d.world_model,
        world_models: d.world_model_sizes.iter().copied().zip(d.world_model_overrides.iter().copied()).collect(),
        armor_insert: super::item_mods::armor_insert(w, d),
        compost_bait_value,
        mods,
        itemid,
        shortname: d.shortname.clone(),
        stackable: d.stackable,
        flags: d.flags,
        condition: ConditionDef { enabled: d.max_condition.is_some(), max: d.condition_max, ..ConditionDef::default() },
        item_type: d.item_type,
        quick_despawn: d.quick_despawn,
        despawn_multiplier: d.despawn_multiplier,
        redirect_of: d.redirect_of,
        wearable: d.wearable,
        ..GDef::default()
    })
}

impl FromProbe for ItemGraph {
    fn from_probe(cx: &mut Cx, _: &str) -> Result<Self, String> {
        let mut g = ItemGraph::default();
        for n in items::nodes(cx.v, ITEM) {
            if let Some(id) = items::info(n) {
                let d = def(cx.world, id).ok_or_else(|| format!("{ITEM}.info {id}: no such ItemDefinition"))?;
                g.defs.insert(id, d);
            }
            g.add_item(item_from(&n.v));
        }
        for n in items::nodes(cx.v, CONTAINER) {
            g.add_container(container_from(&n.v));
        }
        link_contents(cx, &mut g)?;
        Ok(g)
    }
}

/// Nodes carry no references: a held item's `contents` come from its holder's save, when the vector
/// recorded the container and everything in it (else the graph would hold a part of the list).
fn link_contents(cx: &Cx, g: &mut ItemGraph) -> Result<(), String> {
    let uids: Vec<u64> = g.items.iter().map(|i| i.as_ref().map_or(0, |i| i.uid)).collect();
    let boxes: Vec<u64> = g.containers.iter().map(|c| c.as_ref().map_or(0, |c| c.uid)).collect();
    let item_at = |uid: u64| uids.iter().position(|&u| u == uid).map(|i| ItemRef(i as u32));
    for save in cx.v.pre.nodes.iter().filter_map(|n| n.save.as_deref()) {
        let e = super::scope::decode(save)?;
        for &uid in uids.iter().filter(|&&u| u != 0) {
            let Some(held) = super::item_arg::saved(&e, uid).and_then(|i| i.contents.as_deref()) else { continue };
            let list: Option<Vec<ItemRef>> = held.contents.iter().map(|c| item_at(c.uid.0)).collect();
            let at = boxes.iter().position(|&u| u == held.uid.0).map(|c| ContainerRef(c as u32));
            let (Some(owner), Some(list), Some(at)) = (item_at(uid), list, at) else { continue };
            for &c in &list {
                g.item_mut(c).parent = Some(at);
            }
            g.item_mut(owner).contents = Some(at);
            let c = g.container_mut(at);
            c.parent = Some(owner);
            c.item_list = list;
        }
    }
    Ok(())
}

/// The convars, as the bench holds them (the vector's statics set them first).
impl FromProbe for DespawnVars {
    fn from_probe(cx: &mut Cx, _: &str) -> Result<Self, String> {
        fn var<T: FromValue>(cx: &Cx, name: &str) -> Result<T, String> {
            let path = format!("ConVar.Server.{name}");
            super::fields::read_static_or_convar(cx.world, &path).and_then(|v| T::from_value(&v)).ok_or_else(|| format!("{path}: no convar"))
        }
        Ok(Self { quick: var(cx, "itemdespawn_quick")?, base: var(cx, "itemdespawn")?, max_mult: var(cx, "itemdespawn_container_max_multiplier")? })
    }
}

/// `MoveToContainer`'s optional args by vanilla's names; an unrecorded one keeps its default.
impl FromProbe for MoveOpts {
    fn from_probe(cx: &mut Cx, _: &str) -> Result<Self, String> {
        fn opt<T: FromValue>(cx: &Cx, name: &str, or: T) -> Result<T, String> {
            cx.v.args.get(name).map_or(Ok(or), |v| T::from_value(v).ok_or_else(|| format!("arg {name}: can't decode {v}")))
        }
        let d = MoveOpts::default();
        Ok(Self {
            allow_stack: opt(cx, "allowStack", d.allow_stack)?,
            ignore_stack_limit: opt(cx, "ignoreStackLimit", d.ignore_stack_limit)?,
            source: opt(cx, "sourcePlayer", d.source)?,
            allow_swap: opt(cx, "allowSwap", d.allow_swap)?,
        })
    }
}

impl ToWorld for ItemGraph {
    fn put(self, _: &mut bevy_ecs::world::World, v: &rsf_vectors::Vector) -> Result<(), String> {
        let Some(n) = v.this() else { return Ok(()) };
        if items::this_is(v, ITEM) {
            items::put_this(item_to(self.item(ItemRef(0)), &n.v));
        } else if items::this_is(v, CONTAINER) {
            items::put_this(container_to(self.container(ContainerRef(0)), &n.v));
        }
        Ok(())
    }
}

fn index(cx: &mut Cx, name: &str, ty: &str, key: &str) -> Result<Option<u32>, String> {
    items::index(cx, name, ty, key)?.map(|i| u32::try_from(i).map_err(|_| format!("arg {name}: index"))).transpose()
}

impl FromProbe for Option<ItemRef> {
    fn from_probe(cx: &mut Cx, name: &str) -> Result<Self, String> {
        Ok(index(cx, name, ITEM, "item")?.map(ItemRef))
    }
}

impl FromProbe for ItemRef {
    fn from_probe(cx: &mut Cx, name: &str) -> Result<Self, String> {
        Option::<ItemRef>::from_probe(cx, name)?.ok_or_else(|| format!("arg {name}: null"))
    }
}

impl FromProbe for Option<ContainerRef> {
    fn from_probe(cx: &mut Cx, name: &str) -> Result<Self, String> {
        Ok(index(cx, name, CONTAINER, "container")?.map(ContainerRef))
    }
}

impl FromProbe for ContainerRef {
    fn from_probe(cx: &mut Cx, name: &str) -> Result<Self, String> {
        Option::<ContainerRef>::from_probe(cx, name)?.ok_or_else(|| format!("arg {name}: null"))
    }
}
