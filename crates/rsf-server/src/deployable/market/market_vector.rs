//! The marketplace's and its terminals' unsaved fields for the vector bench (docs/net/PROBES.md § Vectors).

use bevy_ecs::prelude::*;
use rsf_proto::generated::protobuf::MarketTerminal;

use super::marketplace::MarketCharge;
use super::terminal::{self, int_field, state, state_mut};
use crate::deployable::ctx;
use crate::probe::V;
use crate::vector::{FromValue, Json};
use crate::watch::Field;

fn value<T: FromValue>(v: &Json) -> Result<T, String> {
    T::from_value(v).ok_or_else(|| format!("can't decode {v}"))
}

fn put(w: &mut World, e: Entity, f: impl FnOnce(&mut MarketTerminal)) -> Result<(), String> {
    state_mut(w, e).map(|mut t| f(&mut t)).ok_or_else(|| "not a market terminal".to_owned())
}

fn charge(w: &mut World, e: Entity, f: impl FnOnce(&mut MarketCharge)) -> Result<(), String> {
    w.get_mut::<MarketCharge>(e).map(|mut c| f(&mut c)).ok_or_else(|| "not a marketplace".to_owned())
}

macro_rules! terminal_field {
    ($path:literal, |$t:ident| $read:expr, |$m:ident, $v:ident| $put:expr) => {
        crate::probe::inventory::submit! {
            Field {
                path: $path,
                read: |w, e| state(w, e).map(|$t| $read),
                set: Some(|w, e, v| { let $v = value(v)?; put(w, e, |$m| $put) }),
            }
        }
    };
}

macro_rules! prefab_int {
    ($($path:literal),*) => {$(
        crate::probe::inventory::submit! {
            Field {
                path: $path,
                read: |w, e| ctx::is(w, e, terminal::CLASS).then(|| V::Int(int_field(w, e, $path).into())),
                set: None,
            }
        }
    )*};
}

macro_rules! charge_field {
    ($path:literal, $f:ident, $v:ident) => {
        crate::probe::inventory::submit! {
            Field {
                path: $path,
                read: |w, e| w.get::<MarketCharge>(e).map(|c| V::$v(c.$f)),
                set: Some(|w, e, v| { let x = value(v)?; charge(w, e, |c| c.$f = x) }),
            }
        }
    };
}

terminal_field!("_customerSteamId", |t| V::Id(t.customer_steam_id), |t, v| t.customer_steam_id = v);
terminal_field!("_customerName", |t| t.customer_name.clone().map_or(V::Null, V::Str), |t, v| t.customer_name = v);
terminal_field!("_timeUntilCustomerExpiry", |t| V::F32(t.time_until_expiry), |t, v| t.time_until_expiry = v);
prefab_int!("deliveryFeeAmount", "lockToCustomerDuration", "orderTimeout");
charge_field!("currentCharge", current, F32);
charge_field!("lastChargeTickTime", last_tick, F32);
charge_field!("acceptingOrders", accepting, Bool);
charge_field!("hasAppliedAcceptingOrders", applied, Bool);
charge_field!("hasRestoredCharge", restored, Bool);
