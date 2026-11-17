//! `ServerUsers`: owners, moderators, bans and skip-queue ids, kept in vanilla's
//! `server/<identity>/cfg/{bans,users}.cfg` (`cfg`). Expired entries go lazily, on lookup.
//! Commands: `admin`; docs/server/ADMIN.md.

pub mod cfg;

use std::collections::HashMap;
use std::path::PathBuf;

use bevy_ecs::prelude::*;

/// `ServerUsers.UserGroup`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UserGroup {
    None,
    Owner,
    Moderator,
    Banned,
    SkipQueue,
}

impl UserGroup {
    /// The enum's name, as vanilla's replies print it.
    pub fn name(self) -> &'static str {
        match self {
            Self::None => "None",
            Self::Owner => "Owner",
            Self::Moderator => "Moderator",
            Self::Banned => "Banned",
            Self::SkipQueue => "SkipQueue",
        }
    }
}

/// `ServerUsers.User`; `expiry` ≤ 0 is permanent, else `Epoch` seconds.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct User {
    pub steamid: u64,
    pub group: UserGroup,
    pub username: String,
    pub notes: String,
    pub expiry: i64,
}

impl User {
    /// port: ServerUsers.User.IsExpired
    #[crate::probe::hit]
    pub fn is_expired(&self, now: i64) -> bool {
        self.expiry > 0 && now > self.expiry
    }
}

/// `ServerUsers.users`. Iteration order is a .NET `Dictionary`'s (insertion order, a removed
/// entry's slot reused by the next add, most recent first): Save and the ban lists print in it.
#[derive(Resource, Debug, Clone, Default)]
pub struct ServerUsers {
    slots: Vec<Option<User>>,
    free: Vec<usize>,
    index: HashMap<u64, usize>,
    /// `Server.GetServerFolder("cfg")`; `None` keeps everything in memory (tests, tools).
    pub dir: Option<PathBuf>,
}

impl ServerUsers {
    pub fn new(dir: Option<PathBuf>) -> Self {
        Self { dir, ..Default::default() }
    }

    /// port: ServerUsers.Remove
    #[crate::probe::hit]
    pub fn remove(&mut self, id: u64) {
        if let Some(i) = self.index.remove(&id) {
            self.slots[i] = None;
            self.free.push(i);
        }
    }

    /// port: ServerUsers.Set — one group per id: replaces any entry.
    #[crate::probe::hit]
    pub fn set(&mut self, id: u64, group: UserGroup, username: &str, notes: &str, expiry: i64) {
        self.remove(id);
        let user = User {
            steamid: id,
            group,
            username: username.to_owned(),
            notes: notes.to_owned(),
            expiry,
        };
        let i = match self.free.pop() {
            Some(i) => {
                self.slots[i] = Some(user);
                i
            }
            None => {
                self.slots.push(Some(user));
                self.slots.len() - 1
            }
        };
        self.index.insert(id, i);
    }

    /// port: ServerUsers.Get — an expired entry is removed and reads as absent.
    #[crate::probe::hit]
    pub fn get(&mut self, id: u64, now: i64) -> Option<&User> {
        let i = *self.index.get(&id)?;
        if self.slots[i].as_ref().is_some_and(|u| u.is_expired(now)) {
            self.remove(id);
            return None;
        }
        self.slots[i].as_ref()
    }

    /// The group of [`ServerUsers::get`]'s entry, `None` when there is none.
    pub fn group(&mut self, id: u64, now: i64) -> UserGroup {
        self.get(id, now).map_or(UserGroup::None, |u| u.group)
    }

    /// port: ServerUsers.Is
    #[crate::probe::hit]
    pub fn is(&mut self, id: u64, group: UserGroup, now: i64) -> bool {
        self.get(id, now).is_some_and(|u| u.group == group)
    }

    /// port: ServerUsers.GetAll — unexpired members of `group`, in dictionary order.
    #[crate::probe::hit]
    pub fn all(&self, group: UserGroup, now: i64) -> impl Iterator<Item = &User> {
        self.slots
            .iter()
            .flatten()
            .filter(move |u| u.group == group && !u.is_expired(now))
    }

    /// port: ServerUsers.Clear
    #[crate::probe::hit]
    pub fn clear(&mut self) {
        self.slots.clear();
        self.free.clear();
        self.index.clear();
    }

    /// Save's first step: every expired entry removed, in dictionary order.
    pub fn remove_expired(&mut self, now: i64) {
        let gone: Vec<u64> = self
            .slots
            .iter()
            .flatten()
            .filter(|u| u.is_expired(now))
            .map(|u| u.steamid)
            .collect();
        for id in gone {
            self.remove(id);
        }
    }

    /// port: ServerUsers.BanListString — `banlist`, and with the header `listid`.
    #[crate::probe::hit]
    pub fn ban_list_string(&self, header: bool, now: i64) -> String {
        let bans: Vec<&User> = self.all(UserGroup::Banned, now).collect();
        let mut s = String::new();
        if header {
            match bans.len() {
                0 => return "ID filter list: empty\n".into(),
                1 => s.push_str("ID filter list: 1 entry\n"),
                n => s.push_str(&format!("ID filter list: {n} entries\n")),
            }
        }
        for (n, u) in bans.iter().enumerate() {
            let left = if u.expiry > 0 {
                format!("{:.3} min", (u.expiry - now) as f64 / 60.0)
            } else {
                "permanent".into()
            };
            s.push_str(&format!("{} {} : {left}\n", n + 1, u.steamid));
        }
        s
    }

    /// port: ServerUsers.BanListStringEx — `banlistex`.
    #[crate::probe::hit]
    pub fn ban_list_string_ex(&self, now: i64) -> String {
        use crate::console_args::quote_safe;
        self.all(UserGroup::Banned, now)
            .enumerate()
            .map(|(n, u)| {
                let (name, notes) = (quote_safe(&u.username), quote_safe(&u.notes));
                format!("{} {} {name} {notes} {}\n", n + 1, u.steamid, u.expiry)
            })
            .collect()
    }
}

/// `Epoch.Current` as `ServerUsers` compares it.
pub fn now(world: &World) -> i64 {
    i64::from(crate::persist::epoch_now(world))
}

/// `ServerUsers.Is(id, Banned)` (an expired ban is dropped on the way); false without the resource.
pub fn is_banned(world: &mut World, steamid: u64) -> bool {
    let now = now(world);
    world
        .get_resource_mut::<ServerUsers>()
        .is_some_and(|mut u| u.is(steamid, UserGroup::Banned, now))
}

/// The group `steamid` is in now (`ServerUsers.Get(id)?.group ?? None`).
pub fn group_of(world: &mut World, steamid: u64) -> UserGroup {
    let now = now(world);
    world
        .get_resource_mut::<ServerUsers>()
        .map_or(UserGroup::None, |mut u| u.group(steamid, now))
}

/// `ServerUsers.Set` from a command, with its Oxide hooks (OnServerUserRemove, OnServerUserSet).
pub fn set_hooked(world: &mut World, id: u64, group: UserGroup, name: &str, notes: &str, expiry: i64) {
    world.resource_mut::<ServerUsers>().set(id, group, name, notes, expiry);
    crate::plugins::world_hooks::server_user_set(world, id, group as i32, name, notes, expiry);
}

/// `ServerUsers.Remove` from a command, with its Oxide hook (OnServerUserRemove).
pub fn remove_hooked(world: &mut World, id: u64) {
    crate::plugins::world_hooks::server_user_remove(world, id);
    world.resource_mut::<ServerUsers>().remove(id);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn order_follows_dotnet_dictionary_slot_reuse() {
        let mut u = ServerUsers::default();
        for id in [1, 2, 3] {
            u.set(id, UserGroup::Banned, "", "", -1);
        }
        u.remove(1);
        u.remove(3);
        u.set(4, UserGroup::Banned, "", "", -1);
        let ids: Vec<u64> = u.all(UserGroup::Banned, 0).map(|x| x.steamid).collect();
        assert_eq!(ids, [2, 4]);
        u.set(5, UserGroup::Banned, "", "", -1);
        let ids: Vec<u64> = u.all(UserGroup::Banned, 0).map(|x| x.steamid).collect();
        assert_eq!(ids, [5, 2, 4]);
    }

    #[test]
    fn expired_entries_vanish_on_get() {
        let mut u = ServerUsers::default();
        u.set(9, UserGroup::Banned, "n", "r", 100);
        assert!(u.is(9, UserGroup::Banned, 100));
        assert!(!u.is(9, UserGroup::Banned, 101));
        assert!(u.get(9, 0).is_none(), "removed, not just hidden");
    }
}
