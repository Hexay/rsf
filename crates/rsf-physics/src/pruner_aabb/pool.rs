//! port: Sq::PruningPool (SqPruningPool.cpp/.h, PhysX 4.1.2): objects in dense arrays, a removal
//! moves the last object into the hole, handles are recycled LIFO through `handle_to_index`.
//! Slots past the live count keep what they held, as PhysX's arrays do: the bucket tree reads
//! the relocated object's box at its old index before its fixup.

use super::Box3;

pub(crate) const INVALID: u32 = u32::MAX;

#[derive(Default)]
pub(crate) struct Pool {
    n: u32,
    pub(crate) boxes: Vec<Box3>,
    pub(crate) payloads: Vec<u64>,
    index_to_handle: Vec<u32>,
    handle_to_index: Vec<u32>,
    first_recycled: Option<u32>,
}

impl Pool {
    pub(crate) fn len(&self) -> u32 {
        self.n
    }

    pub(crate) fn index(&self, handle: u32) -> u32 {
        self.handle_to_index[handle as usize]
    }

    /// The live objects' boxes (`getCurrentWorldBoxes` up to `getNbActiveObjects`).
    pub(crate) fn live_boxes(&self) -> &[Box3] {
        &self.boxes[..self.n as usize]
    }

    fn put<T: Copy>(v: &mut Vec<T>, i: u32, x: T) {
        if (i as usize) < v.len() {
            v[i as usize] = x;
        } else {
            v.push(x);
        }
    }

    /// PhysX:PruningPool.addObjects (one object)
    pub(crate) fn add(&mut self, bounds: Box3, payload: u64) -> u32 {
        let index = self.n;
        self.n += 1;
        let handle = match self.first_recycled {
            Some(h) => {
                let next = self.handle_to_index[h as usize];
                self.first_recycled = (next != INVALID).then_some(next);
                h
            }
            None => index,
        };
        Self::put(&mut self.boxes, index, bounds);
        Self::put(&mut self.payloads, index, payload);
        Self::put(&mut self.index_to_handle, index, handle);
        Self::put(&mut self.handle_to_index, handle, index);
        handle
    }

    /// PhysX:PruningPool.removeObject — returns the last index (the object moved into the hole, or
    /// the removed one itself when it was last).
    pub(crate) fn remove(&mut self, handle: u32) -> u32 {
        let removed = self.index(handle);
        self.n -= 1;
        let last = self.n;
        if last != removed {
            let last_handle = self.index_to_handle[last as usize];
            self.boxes[removed as usize] = self.boxes[last as usize];
            self.payloads[removed as usize] = self.payloads[last as usize];
            self.index_to_handle[removed as usize] = last_handle;
            self.handle_to_index[last_handle as usize] = removed;
        }
        self.handle_to_index[handle as usize] = self.first_recycled.unwrap_or(INVALID);
        self.first_recycled = Some(handle);
        last
    }
}
