//! Item definitions from the player's install (`rsf_assets::items`), loaded off the main thread;
//! names and melee timing are unknown (`None`) until they arrive.

use crate::assets::AssetDb;
use bevy::prelude::*;
use crossbeam_channel::{Receiver, bounded};
use rsf_assets::items::{ItemDef, ItemDefs};
use rsf_client::PlayerState;
use std::sync::Arc;

#[derive(Resource, Default)]
pub struct Items {
    pub defs: Option<Arc<ItemDefs>>,
    rx: Option<Receiver<Result<ItemDefs, String>>>,
}

impl Items {
    pub fn get(&self, itemid: i32) -> Option<&ItemDef> {
        self.defs.as_deref()?.get(itemid)
    }

    /// The display name, or `#itemid` before the definitions load (or for an unknown id).
    pub fn name(&self, itemid: i32) -> String {
        self.get(itemid)
            .map_or_else(|| format!("#{itemid}"), |d| d.display_name.clone())
    }

    /// The definition of the item `uid` in our inventory.
    pub fn of_item(&self, state: &PlayerState, uid: u64) -> Option<&ItemDef> {
        self.get(state.inventory.find(uid)?.itemid)
    }
}

pub fn start_item_load(db: Res<AssetDb>, mut items: ResMut<Items>) {
    let (tx, rx) = bounded(1);
    let db = *db;
    std::thread::Builder::new()
        .name("rsf-items".into())
        .spawn(move || {
            let t = std::time::Instant::now();
            let r = ItemDefs::load(db.res, db.catalog).map_err(|e| e.to_string());
            if let Ok(d) = &r {
                info!("items: {} definitions in {:.2?}", d.len(), t.elapsed());
            }
            _ = tx.send(r);
        })
        .map_or_else(|e| error!("item loader thread: {e}"), |_| items.rx = Some(rx));
}

pub fn receive_items(mut items: ResMut<Items>) {
    let Some(r) = items.rx.as_ref().and_then(|rx| rx.try_recv().ok()) else {
        return;
    };
    items.rx = None;
    match r {
        Ok(d) => items.defs = Some(Arc::new(d)),
        Err(e) => error!("item definitions: {e} (names show as #itemid, melee uses defaults)"),
    }
}
