//! Vector state paths of a vending machine (`crate::watch::Field`): the pending order,
//! `purchasingPlayers`, an invisible machine's `hasCurrentPlayerPurchasedSomething`.

use bevy_ecs::prelude::*;
use rsf_deploy::vending::Machine;

use super::vending::Vending;
use super::vending_guard::Purchasing;
use crate::probe::V;
use crate::vector::{Json, net_entity};
use crate::watch::Field;

fn read(w: &World, e: Entity, f: fn(&Machine) -> V) -> Option<V> {
    w.get::<Vending>(e).map(|v| f(&v.m))
}

fn set(w: &mut World, e: Entity, f: impl FnOnce(&mut Machine)) -> Result<(), String> {
    let mut v = w.get_mut::<Vending>(e).ok_or("not a vending machine")?;
    f(&mut v.m);
    Ok(())
}

fn int(v: &Json) -> Result<i32, String> {
    v.as_i64().and_then(|x| i32::try_from(x).ok()).ok_or_else(|| format!("not an int: {v}"))
}

crate::probe::inventory::submit! {
    Field {
        path: "vend_Player",
        read: |w, e| read(w, e, |m| m.pending.player.map_or(V::Null, V::Id)),
        set: Some(|w, e, v| {
            let id = net_entity(w, v)?.map(|p| crate::deployable::ctx::net_id(w, p));
            set(w, e, |m| m.pending.player = id)
        }),
    }
}

crate::probe::inventory::submit! {
    Field {
        path: "vend_sellOrderID",
        read: |w, e| read(w, e, |m| V::Int(m.pending.sell_order_id.into())),
        set: Some(|w, e, v| { let x = int(v)?; set(w, e, |m| m.pending.sell_order_id = x) }),
    }
}

crate::probe::inventory::submit! {
    Field {
        path: "vend_numberOfTransactions",
        read: |w, e| read(w, e, |m| V::Int(m.pending.transactions.into())),
        set: Some(|w, e, v| { let x = int(v)?; set(w, e, |m| m.pending.transactions = x) }),
    }
}

crate::probe::inventory::submit! {
    Field {
        path: "__sync_PendingItemId",
        read: |w, e| read(w, e, |m| V::Int(m.pending_item_id.into())),
        set: Some(|w, e, v| { let x = int(v)?; set(w, e, |m| m.pending_item_id = x) }),
    }
}

crate::probe::inventory::submit! {
    Field {
        path: "transactionActive",
        read: |w, e| read(w, e, |m| V::Bool(m.transaction_active)),
        set: Some(|w, e, v| { let x = v.as_bool().ok_or("not a bool")?; set(w, e, |m| m.transaction_active = x) }),
    }
}

crate::probe::inventory::submit! {
    Field {
        path: "purchasingPlayers",
        read: |w, e| {
            w.get::<Vending>(e).is_some().then(|| {
                let list = w.get::<Purchasing>(e).map(|p| p.0.as_slice()).unwrap_or_default();
                V::Json(Json::Array(list.iter().map(|&p| V::ent(w, p).json()).collect()))
            })
        },
        set: Some(|w, e, v| {
            w.get::<Vending>(e).ok_or("not a vending machine")?;
            let ids = v.as_array().ok_or_else(|| format!("not a list: {v}"))?;
            let list = ids.iter().map(|id| net_entity(w, id)?.ok_or_else(|| "null player".to_owned())).collect::<Result<_, _>>()?;
            w.entity_mut(e).insert(Purchasing(list));
            Ok(())
        }),
    }
}

crate::probe::inventory::submit! {
    Field {
        path: "hasCurrentPlayerPurchasedSomething",
        read: |w, e| super::vending_invisible::is_invisible(w, e).then(|| V::Bool(super::vending_invisible::purchased(w, e))),
        set: Some(|w, e, v| {
            let x = v.as_bool().ok_or("not a bool")?;
            super::vending_invisible::set_purchased(w, e, x);
            Ok(())
        }),
    }
}
