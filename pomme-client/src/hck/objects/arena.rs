//! Small generational arena used by dynamic object collections.
//!
//! Generations prevent a stale path from resolving to a different object when
//! a removed slot is reused.

use std::marker::PhantomData;

pub(crate) trait ArenaKey: Copy + Eq {
    fn from_parts(slot: u32, generation: u32) -> Self;
    fn slot(self) -> u32;
    fn generation(self) -> u32;
}

struct Slot<T> {
    generation: u32,
    value: Option<T>,
}

pub(crate) struct GenerationalArena<T, I: ArenaKey> {
    slots: Vec<Slot<T>>,
    free: Vec<u32>,
    len: usize,
    id_type: PhantomData<fn() -> I>,
}

impl<T, I: ArenaKey> Default for GenerationalArena<T, I> {
    fn default() -> Self {
        Self {
            slots: Vec::new(),
            free: Vec::new(),
            len: 0,
            id_type: PhantomData,
        }
    }
}

impl<T, I: ArenaKey> GenerationalArena<T, I> {
    pub(crate) fn new() -> Self {
        Self::default()
    }

    pub(crate) fn insert(&mut self, value: T) -> I {
        self.len += 1;

        if let Some(slot_index) = self.free.pop() {
            let slot = &mut self.slots[slot_index as usize];
            debug_assert!(slot.value.is_none());
            slot.value = Some(value);
            return I::from_parts(slot_index, slot.generation);
        }

        let slot_index = u32::try_from(self.slots.len())
            .expect("generational arena exhausted its u32 slot index space");
        self.slots.push(Slot {
            generation: 0,
            value: Some(value),
        });
        I::from_parts(slot_index, 0)
    }

    pub(crate) fn get(&self, id: I) -> Option<&T> {
        let slot = self.slots.get(id.slot() as usize)?;
        if slot.generation == id.generation() {
            slot.value.as_ref()
        } else {
            None
        }
    }

    pub(crate) fn get_mut(&mut self, id: I) -> Option<&mut T> {
        let slot = self.slots.get_mut(id.slot() as usize)?;
        if slot.generation == id.generation() {
            slot.value.as_mut()
        } else {
            None
        }
    }

    pub(crate) fn remove(&mut self, id: I) -> Option<T> {
        let slot_index = id.slot() as usize;
        let slot = self.slots.get_mut(slot_index)?;

        if slot.generation != id.generation() {
            return None;
        }

        let value = slot.value.take()?;
        self.len -= 1;

        // Retire a slot instead of wrapping its generation and making an old
        // identity valid again. Exhaustion would require 2^32 removals of the
        // same slot, but the invariant is cheap to preserve.
        if slot.generation != u32::MAX {
            slot.generation += 1;
            self.free.push(id.slot());
        }

        Some(value)
    }

    pub(crate) fn contains(&self, id: I) -> bool {
        self.get(id).is_some()
    }

    pub(crate) fn len(&self) -> usize {
        self.len
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.len == 0
    }

    pub(crate) fn iter(&self) -> impl Iterator<Item = (I, &T)> {
        self.slots
            .iter()
            .enumerate()
            .filter_map(|(index, slot)| {
                slot.value.as_ref().map(|value| {
                    (
                        I::from_parts(index as u32, slot.generation),
                        value,
                    )
                })
            })
    }
}

#[cfg(test)]
mod tests {
    use super::super::id::ServerId;
    use super::GenerationalArena;

    #[test]
    fn reused_slots_get_a_new_generation() {
        let mut arena = GenerationalArena::<&str, ServerId>::new();
        let first = arena.insert("first");

        assert_eq!(arena.remove(first), Some("first"));
        assert!(arena.get(first).is_none());

        let second = arena.insert("second");
        assert_eq!(first.slot(), second.slot());
        assert_ne!(first.generation(), second.generation());
        assert!(arena.get(first).is_none());
        assert_eq!(arena.get(second), Some(&"second"));
    }
}
