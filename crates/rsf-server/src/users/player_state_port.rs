//! `PlayerStateManager` over Facepunch's `MruDictionary` (PlayerStateManager.cs,
//! Facepunch.System/MruDictionary.cs). Persistence (`UserPersistance`) is [`StateStore`];
//! an evicted state is saved (`FreeOldState`). Breadth pass: unwired.

use std::collections::{HashMap, VecDeque};
use std::hash::Hash;

use rsf_proto::Message;
use rsf_proto::generated::protobuf::PlayerState;

/// `MruDictionary<K, V>`: most recently used first; adding past capacity evicts the last.
#[derive(Debug, Clone)]
pub struct MruDictionary<K, V> {
    capacity: usize,
    order: VecDeque<K>,
    map: HashMap<K, V>,
    pub eviction_count: i64,
}

impl<K: Eq + Hash + Clone, V> MruDictionary<K, V> {
    pub fn new(capacity: usize) -> Self {
        Self { capacity, order: VecDeque::new(), map: HashMap::new(), eviction_count: 0 }
    }

    pub fn capacity(&self) -> usize {
        self.capacity
    }

    pub fn count(&self) -> usize {
        self.order.len()
    }

    /// port: MruDictionary.Add — a duplicate key is an error; full: the last entry evicted first.
    #[crate::probe::hit]
    pub fn add(&mut self, key: K, value: V, evicted: &mut Vec<(K, V)>) -> Result<(), &'static str> {
        if self.map.contains_key(&key) {
            return Err("An item with the same key has already been added.");
        }
        if self.map.len() >= self.capacity {
            self.remove_last(evicted);
        }
        self.order.push_front(key.clone());
        self.map.insert(key, value);
        Ok(())
    }

    /// port: MruDictionary.Remove — the value goes to the recycler (`evicted`), not counted.
    #[crate::probe::hit]
    pub fn remove(&mut self, key: &K, recycled: &mut Vec<(K, V)>) {
        if let Some(v) = self.map.remove(key) {
            self.order.retain(|k| k != key);
            recycled.push((key.clone(), v));
        }
    }

    fn remove_last(&mut self, evicted: &mut Vec<(K, V)>) {
        if let Some(k) = self.order.pop_back()
            && let Some(v) = self.map.remove(&k)
        {
            evicted.push((k, v));
            self.eviction_count += 1;
        }
    }

    /// port: MruDictionary.TryGetValue — a hit moves to the front.
    #[crate::probe::hit]
    pub fn try_get_value(&mut self, key: &K) -> Option<&mut V> {
        if self.map.contains_key(key) {
            if let Some(i) = self.order.iter().position(|k| k == key)
                && let Some(k) = self.order.remove(i)
            {
                self.order.push_front(k);
            }
            return self.map.get_mut(key);
        }
        None
    }

    /// port: MruDictionary.TryGetValueReadOnly — no reordering.
    #[crate::probe::hit]
    pub fn try_get_value_read_only(&self, key: &K) -> Option<&V> {
        self.map.get(key)
    }

    /// port: MruDictionary.SetCapacity — shrinking evicts from the back.
    #[crate::probe::hit]
    pub fn set_capacity(&mut self, new_capacity: usize, evicted: &mut Vec<(K, V)>) {
        while self.count() > new_capacity {
            self.remove_last(evicted);
        }
        self.capacity = new_capacity;
    }
}

/// `UserPersistance`'s player-state table.
pub trait StateStore {
    fn get_player_state(&self, player_id: u64) -> Option<Vec<u8>>;
    fn set_player_state(&mut self, player_id: u64, state: Vec<u8>);
    fn reset_player_state(&mut self, player_id: u64);
}

/// `PlayerStateManager`.
#[derive(Debug, Clone)]
pub struct PlayerStateManager {
    pub cache: MruDictionary<u64, PlayerState>,
}

impl Default for PlayerStateManager {
    fn default() -> Self {
        Self { cache: MruDictionary::new(10_000) }
    }
}

impl PlayerStateManager {
    /// port: PlayerStateManager.get_CacheSize
    #[crate::probe::hit]
    pub fn cache_size(&self) -> i32 {
        self.cache.capacity() as i32
    }

    /// port: PlayerStateManager.set_CacheSize — evicted states are saved.
    #[crate::probe::hit]
    pub fn set_cache_size(&mut self, value: i32, store: &mut dyn StateStore) {
        let mut evicted = Vec::new();
        self.cache.set_capacity(value.max(0) as usize, &mut evicted);
        Self::free_old_states(evicted, store);
    }

    /// port: PlayerStateManager.Get — cached, else loaded from the store (a failed decode is
    /// logged and replaced by a fresh state), cached either way.
    #[crate::probe::hit]
    pub fn get(&mut self, player_id: u64, store: &mut dyn StateStore, now_timestamp: f64) -> Option<&mut PlayerState> {
        if self.cache.try_get_value_read_only(&player_id).is_none() {
            let state = match store.get_player_state(player_id).filter(|b| !b.is_empty()) {
                Some(bytes) => match PlayerState::decode(&bytes, rsf_proto::Limits::NONE) {
                    Ok(mut s) => {
                        on_player_state_loaded(&mut s, now_timestamp);
                        s
                    }
                    Err(err) => {
                        tracing::error!("Failed to load player state for {player_id}: {err:?}");
                        PlayerState::default()
                    }
                },
                None => PlayerState::default(),
            };
            let mut evicted = Vec::new();
            let _ = self.cache.add(player_id, state, &mut evicted);
            Self::free_old_states(evicted, store);
        }
        self.cache.try_get_value(&player_id)
    }

    /// port: PlayerStateManager.GetCached — no load, no reorder.
    #[crate::probe::hit]
    pub fn get_cached(&self, player_id: u64) -> Option<&PlayerState> {
        self.cache.try_get_value_read_only(&player_id)
    }

    /// port: PlayerStateManager.Save — a cached state is written (it moves to the front).
    #[crate::probe::hit]
    pub fn save(&mut self, player_id: u64, store: &mut dyn StateStore) {
        if let Some(s) = self.cache.try_get_value(&player_id) {
            save_state(player_id, s, store);
        }
    }

    /// port: PlayerStateManager.Reset — dropped from the cache (the recycler still saves it),
    /// then reset in the store.
    #[crate::probe::hit]
    pub fn reset(&mut self, player_id: u64, store: &mut dyn StateStore) {
        let mut recycled = Vec::new();
        self.cache.remove(&player_id, &mut recycled);
        Self::free_old_states(recycled, store);
        store.reset_player_state(player_id);
    }

    /// port: PlayerStateManager.FreeOldState — the recycler: save then dispose.
    #[crate::probe::hit]
    fn free_old_states(states: Vec<(u64, PlayerState)>, store: &mut dyn StateStore) {
        for (id, s) in states {
            save_state(id, &s, store);
        }
    }
}

/// port: ConVar.Server.get_player_state_cache_size — 0 without a ServerMgr.
#[crate::probe::hit]
pub fn player_state_cache_size(mgr: Option<&PlayerStateManager>) -> i32 {
    mgr.map_or(0, PlayerStateManager::cache_size)
}

/// port: PlayerStateManager.SaveState — an encode failure is logged.
#[crate::probe::hit]
pub fn save_state(player_id: u64, state: &PlayerState, store: &mut dyn StateStore) {
    match state.to_bytes() {
        Ok(b) => store.set_player_state(player_id, b),
        Err(err) => tracing::error!("Failed to save player state for {player_id}: {err:?}"),
    }
}

/// port: PlayerStateManager.OnPlayerStateLoaded — `unHostileTimestamp` capped at now + 1800 s.
#[crate::probe::hit]
pub fn on_player_state_loaded(state: &mut PlayerState, now_timestamp: f64) {
    state.un_hostile_timestamp = state.un_hostile_timestamp.min(now_timestamp + 1800.0);
}
