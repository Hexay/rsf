//! Item creation/splitting and container stack operations (ammo counts, merge, fraction removal).

use super::item_flags::flag;
use super::mods::ItemModKind;
use super::{ContainerRef, Effect, GItem, ItemGraph, ItemRef, ProjectileDef};
use rsf_proto::generated::protobuf::ItemInstanceData;

impl ProjectileDef {
    /// port: ItemModProjectile.IsAmmo
    #[crate::probe::hit]
    pub fn is_ammo(&self, ammo: i32) -> bool {
        self.ammo_type & ammo != 0
    }

    /// port: ItemModProjectile.GetOverrideProjectile — a skinned weapon's override, else the
    /// default projectile.
    #[crate::probe::hit]
    pub fn override_projectile(&self, firing_from_prefab: u32) -> u32 {
        self.skin_overrides.iter().find(|(w, _)| *w == firing_from_prefab).map_or(self.projectile_object, |(_, p)| *p)
    }
}

#[crate::probe::methods]
impl ItemGraph {
    /// port: ItemManager.Create — server side; the uid is `uids`' next. TODO(exact):
    /// TrySkinChangeItem (`manager::try_skin_change_item`) needs the skin directory.
    #[crate::probe::hit]
    pub fn item_manager_create(&mut self, itemid: i32, amount: i32, skin: u64, stackable_ownership: bool) -> Option<ItemRef> {
        if !self.defs.contains_key(&itemid) {
            self.effects.push(Effect::Log("Creating invalid/missing item!".into()));
            return None;
        }
        if amount <= 0 {
            self.effects.push(Effect::Log("Creating item with less than 1 amount!".into()));
            return None;
        }
        let i = self.add_item(GItem { is_server: true, itemid, amount, skin, max_condition: 100.0, ..Default::default() });
        let uid = self.uids.pop_front().unwrap_or(0);
        self.item_initialize(i, Some(itemid), uid, stackable_ownership);
        Some(i)
    }

    /// port: Item.SplitItem — `n` off the stack as a new item carrying ownership, blueprint,
    /// name and the instance data genetics / level-3 blueprints / food keep.
    #[crate::probe::hit]
    pub fn item_split(&mut self, i: ItemRef, n: i32, stackable_ownership: bool) -> Option<ItemRef> {
        if n <= 0 || n >= self.item(i).amount {
            return None;
        }
        self.item_mut(i).amount -= n;
        let (itemid, skin) = (self.item(i).itemid, self.item(i).skin);
        let new = self.item_manager_create(itemid, n, skin, stackable_ownership)?;
        if self.item(i).ownership.is_some() && self.item(new).ownership.is_some() {
            self.item_transfer_ownership(i, Some(new), n);
        }
        if self.item_is_blueprint(i) {
            let bt = self.item_blueprint_target(i);
            self.item_mut(new).instance_data.get_or_insert_with(Box::default).blueprint_target = bt;
        }
        self.item_mut(new).icon_image_id = self.item(i).icon_image_id;
        self.item_mut(new).name = self.item(i).name.clone();
        let data = self.item(i).instance_data.clone();
        let def = self.def(i).clone();
        if def.genetics && let Some(d) = data.as_ref().filter(|d| d.data_int != 0) {
            self.item_mut(new).instance_data = Some(Box::new(ItemInstanceData { data_int: d.data_int, ..Default::default() }));
        }
        if let Some(d) = data.as_ref().filter(|d| d.data_int > 0 && def.workbench_level == 3) {
            self.item_mut(new).instance_data = Some(Box::new(ItemInstanceData { data_int: d.data_int, ..Default::default() }));
            let on = self.item_is_on(i);
            self.item_set_flag(new, flag::IS_ON, on);
        }
        let food = def.mods.iter().any(|m| matches!(m.kind, ItemModKind::FoodSpoiling { .. }));
        if let Some(d) = data.as_ref().filter(|_| food) {
            self.item_mut(new).instance_data = Some(Box::new(ItemInstanceData {
                data_float: d.data_float,
                refrigerated_seconds: d.refrigerated_seconds,
                ..Default::default()
            }));
            let (r, irc) = (self.item_has_flag(i, flag::REFRIGERATED), self.item_has_flag(i, flag::IN_REFRIGERATED_CONTAINER));
            self.item_set_flag(new, flag::REFRIGERATED, r);
            self.item_set_flag(new, flag::IN_REFRIGERATED_CONTAINER, irc);
        }
        self.item_mark_dirty(i);
        Some(new)
    }

    /// port: Item.GetAmmoAmount(AmmoTypes)
    #[crate::probe::hit]
    pub fn item_ammo_amount(&self, i: ItemRef, ammo: i32) -> i32 {
        let mut num = 0;
        if self.def(i).projectile.as_ref().is_some_and(|p| p.is_ammo(ammo)) {
            num += self.item(i).amount;
        }
        if let Some(c) = self.item(i).contents {
            num += self.container_ammo_amount(c, ammo);
        }
        num
    }

    /// port: ItemContainer.GetAmmoAmount(AmmoTypes)
    #[crate::probe::hit]
    pub fn container_ammo_amount(&self, c: ContainerRef, ammo: i32) -> i32 {
        self.container(c).item_list.iter().map(|&i| self.item_ammo_amount(i, ammo)).sum()
    }

    /// port: ItemContainer.MergeAllStacks — every item out, then back in list order.
    #[crate::probe::hit]
    pub fn container_merge_all_stacks(&mut self, c: ContainerRef) {
        let items = self.container(c).item_list.clone();
        for &i in &items {
            self.item_remove_from_container(i, 0);
        }
        for i in items {
            self.item_move_to_container(i, c, -1, Default::default());
        }
    }

    /// port: ItemContainer.RemoveFractionOfContainer — stacks lose `amount·fraction` with the
    /// remainder carried per definition (first remainder rolled against `random`); singles are
    /// shuffled (seed = the next `random_ints` draw) and the first `round(n·fraction)` taken.
    #[crate::probe::hit]
    pub fn container_remove_fraction(&mut self, c: ContainerRef, removed: &mut Vec<ItemRef>, fraction: f32, stackable_ownership: bool) {
        let fraction = super::mathf_clamp(fraction, 0.0, 1.0);
        if self.container(c).item_list.is_empty() || fraction == 0.0 {
            return;
        }
        let mut singles = Vec::new();
        let mut carry: Vec<(i32, f32)> = Vec::new();
        for k in (0..self.container(c).item_list.len()).rev() {
            let Some(&item) = self.container(c).item_list.get(k) else { continue };
            if self.item(item).amount == 1 {
                singles.push(item);
                continue;
            }
            let num2 = self.item(item).amount as f32 * fraction;
            let mut num3 = crate::math::mathf::floor_to_int(num2);
            let mut num4 = num2 - num3 as f32;
            let itemid = self.item(item).itemid;
            if num4 > 0.0 {
                match carry.iter_mut().find(|(d, _)| *d == itemid) {
                    None => {
                        let num5 = num4;
                        if self.random.pop_front().unwrap_or(0.0) < num5 {
                            num4 = -1.0 + num5;
                            num3 += 1;
                        } else {
                            num4 += fraction;
                        }
                        carry.push((itemid, num4));
                    }
                    Some((_, v)) => {
                        num4 += *v;
                        if num4 > 1.0 {
                            num3 += 1;
                            num4 -= 1.0;
                        }
                        *v = num4;
                    }
                }
            }
            if num3 > 0 {
                if num3 == self.item(item).amount {
                    removed.push(item);
                    self.item_remove_from_container(item, 0);
                } else if let Some(s) = self.item_split(item, num3, stackable_ownership) {
                    removed.push(s);
                }
            }
        }
        let n = crate::math::mathf::round_to_int(singles.len() as f32 * fraction).max(0) as usize;
        let seed = self.random_ints.pop_front().unwrap_or(0) as u32;
        crate::combat::drop_container::shuffle(&mut singles, seed);
        for &s in singles.iter().take(n) {
            removed.push(s);
            self.item_remove_from_container(s, 0);
        }
    }

    /// port: Item.BlockStackFoodItem — `max_diff` = `Server.maxFoodSpoilTimeDiffForItemStack`,
    /// `threshold` = `Server.normalisedFoodSpoilTimeStackThreshold`.
    #[crate::probe::hit]
    pub fn item_block_stack_food(&self, a: ItemRef, b: ItemRef, max_diff: f32, threshold: f32) -> bool {
        let (Some(da), Some(db)) = (&self.item(a).instance_data, &self.item(b).instance_data) else { return false };
        let def = self.def(a);
        let Some(hours) = def.mods.iter().find_map(|m| match m.kind {
            ItemModKind::FoodSpoiling { total_spoil_time_hours } => Some(total_spoil_time_hours),
            _ => None,
        }) else {
            return false;
        };
        if (da.refrigerated_seconds - db.refrigerated_seconds).abs() >= max_diff && def.refrigerated_time_mod {
            return true;
        }
        let mut ok = (da.data_float - db.data_float).abs() < max_diff;
        if !ok {
            let total = hours * 60.0 * 60.0;
            ok = da.data_float / total > threshold && db.data_float / total > threshold;
        }
        if !ok && let Some(p) = self.item(b).parent {
            ok = self.entity_kind(self.container(p).entity_owner) == Some(super::EntityKind::CookingWorkbench);
        }
        !ok
    }
}
