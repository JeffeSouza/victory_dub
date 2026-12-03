//! Which title buffer holds a range, by an index instead of a walk
//! (`VICTORY_FIND_INDEX=1`, off; after Darner's `BufferIndex`, PR #228 by
//! IridiumLotus, GPL-3.0).
//!
//! `crate::shadow` finds the innermost buffer holding `[address, end)` by
//! walking the buffers that begin at or below `address`, highest first, up
//! to 64 of them, to the first that reaches `end`. Buffers nest (big ones
//! with hundreds of small ones inside), and a range outside every buffer
//! holds nowhere, so such an ask walks all 64. The index is the map's keys
//! in order with a tree of the greatest end over them: the same answer, the
//! 64 included, in a dozen steps. It is made again at the first ask after a
//! buffer came or went ([`KEYS_CHANGED`]), not when a copy is made.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::sync::atomic::AtomicU64;
use std::sync::{Arc, Mutex};

/// Whether asks go by the index.
pub(crate) fn on() -> bool {
    #[cfg(feature = "diagnostics")]
    if let Some(on) = crate::ab::pick("VICTORY_FIND_INDEX") {
        return on;
    }
    #[cfg(test)]
    if let Some(on) = ON_IN_TEST.get() {
        return on;
    }
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| std::env::var("VICTORY_FIND_INDEX").is_ok_and(|v| v.trim() == "1"))
}

#[cfg(test)]
thread_local! {
    /// A test's choice for [`on`], for its thread only.
    pub(crate) static ON_IN_TEST: std::cell::Cell<Option<bool>> = const { std::cell::Cell::new(None) };
}

/// Bumped, under the map's write lock, whenever a buffer comes or goes (its
/// key or its end changes): an index made at another count is of another map.
pub(crate) static KEYS_CHANGED: AtomicU64 = AtomicU64::new(1);

/// The buffers in the map's order with a tree of their ends over them.
pub(crate) struct Index {
    /// The map's keys, in its order.
    keys: Vec<(u64, usize)>,
    /// Leaves from `size` on: each buffer's end, by its place in `keys` (0
    /// past the last); above them the greater of the two below.
    ends: Vec<u64>,
    /// The leaves' count: a power of two, at least one.
    size: usize,
}

impl Index {
    pub(crate) fn of<V>(map: &BTreeMap<(u64, usize), V>, end_of: impl Fn(&V) -> u64) -> Self {
        let size = map.len().next_power_of_two().max(1);
        let mut ends = vec![0u64; 2 * size];
        let mut keys = Vec::with_capacity(map.len());
        for (at, (key, value)) in map.iter().enumerate() {
            keys.push(*key);
            ends[size + at] = end_of(value);
        }
        for node in (1..size).rev() {
            ends[node] = ends[2 * node].max(ends[2 * node + 1]);
        }
        Self { keys, ends, size }
    }

    /// As `map.range(..=(address, usize::MAX)).rev().take(most).find(|e|
    /// e.end >= end)`: the last buffer in the map's order that begins at or
    /// below `address` and ends at or after `end` (above 0), if it is one of
    /// the `most` last that begin there.
    pub(crate) fn find(&self, address: u64, end: u64, most: usize) -> Option<(u64, usize)> {
        let below = self.keys.partition_point(|key| *key <= (address, usize::MAX));
        let mut node = self.size + below.checked_sub(1)?;
        if self.ends[node] < end {
            // Up, until what lies to the left of the way come holds one.
            loop {
                if node == 1 {
                    return None;
                }
                if node & 1 == 1 && self.ends[node - 1] >= end {
                    node -= 1;
                    break;
                }
                node >>= 1;
            }
            // Down to the last of them.
            while node < self.size {
                node = if self.ends[2 * node + 1] >= end { 2 * node + 1 } else { 2 * node };
            }
        }
        let at = node - self.size;
        (below - at <= most).then(|| self.keys[at])
    }
}

/// The index made last, by the [`KEYS_CHANGED`] count it is of.
static SHARED: Mutex<Option<(u64, Arc<Index>)>> = Mutex::new(None);

thread_local! {
    /// This thread's own hold on an index, so that most asks take no lock.
    static MINE: RefCell<Option<(u64, Arc<Index>)>> = const { RefCell::new(None) };
}

/// [`Index::find`] on the index of `map`, which the caller holds (shared) at
/// [`KEYS_CHANGED`]'s count `count`: made from it if this count has none.
pub(crate) fn find<V>(
    map: &BTreeMap<(u64, usize), V>,
    count: u64,
    end_of: impl Fn(&V) -> u64,
    address: u64,
    end: u64,
    most: usize,
) -> Option<(u64, usize)> {
    MINE.with_borrow_mut(|mine| {
        if mine.as_ref().is_none_or(|m| m.0 != count) {
            let mut shared = SHARED.lock().unwrap_or_else(|e| e.into_inner());
            let index = match shared.as_ref() {
                Some((at, index)) if *at == count => index.clone(),
                _ => {
                    let index = Arc::new(Index::of(map, end_of));
                    // (A thread that held the map at a later count keeps its own.)
                    if shared.as_ref().is_none_or(|s| s.0 < count) {
                        *shared = Some((count, index.clone()));
                    }
                    index
                }
            };
            *mine = Some((count, index));
        }
        mine.as_ref().and_then(|(_, index)| index.find(address, end, most))
    })
}

#[cfg(test)]
mod tests {
    use super::Index;
    use std::collections::BTreeMap;

    /// The index answers as the walk does, its cap included: buffers inside
    /// buffers, buffers sharing a start, ranges outside every buffer and
    /// across a buffer's end, an empty map, and after buffers came and went.
    #[test]
    fn the_index_finds_what_the_walk_finds() {
        let mut map: BTreeMap<(u64, usize), u64> = BTreeMap::new();
        assert_eq!(Index::of(&map, |e| *e).find(0x1000, 0x1040, 64), None);
        let mut seed = 0x9E37_79B9_7F4A_7C15_u64;
        let mut next = move || {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            seed
        };
        let base = 0x7d00_0000_0000_u64;
        let mut live: Vec<(u64, usize)> = Vec::new();
        let (mut held, mut capped) = (0usize, 0usize);
        for round in 0..40 {
            for _ in 0..60 {
                let key = (base + (next() % 4096) * 64, 1 + (next() % 50) as usize);
                let len = match next() % 8 {
                    0 => 64 << 10,
                    1 => 4 << 10,
                    _ => 64 + (next() % 8) * 64,
                };
                map.insert(key, key.0 + len);
                live.push(key);
            }
            for _ in 0..(round % 3) * 20 {
                let key = live.swap_remove((next() % live.len() as u64) as usize);
                map.remove(&key);
            }
            let index = Index::of(&map, |e| *e);
            for _ in 0..2000 {
                let address = base - 512 + next() % (4096 * 64 + (80 << 10));
                let end = address + 1 + next() % 300;
                for most in [64, usize::MAX] {
                    let walk = map.range(..=(address, usize::MAX)).rev().take(most).find(|(_, e)| **e >= end).map(|(k, _)| *k);
                    assert_eq!(index.find(address, end, most), walk, "round {round}: {address:#x}..{end:#x}, {most}");
                    if most == 64 {
                        held += usize::from(walk.is_some());
                    } else if walk.is_some() && index.find(address, end, 64).is_none() {
                        capped += 1;
                    }
                }
            }
        }
        // Both kinds of answer, and asks the cap turns down, all came.
        assert!(held > 8_000 && 40 * 2000 - held > 2_000, "{held}");
        assert!(capped > 0, "no ask was past the 64");
    }
}
