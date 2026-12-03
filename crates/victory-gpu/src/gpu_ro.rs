//! Title memory with a read-only GPU protection, left out of what shaders
//! are declared to write (`VICTORY_GPU_RO_SKIP=1`, off by default).
//!
//! A title can ask for memory with a read-only GPU protection
//! (`PAGE_GRAPHICS_READONLY`, `_EXECUTE` or `_EXECUTE_READ`); on the console
//! shaders cannot store to such pages. One buffer may still span neighbouring
//! regions of different GPU protections (memory its CPU fills next to memory
//! shaders write) and be bound whole as a raw unordered-access view, so the
//! read-only part was declared shader-written: snapshotted, compared, and
//! waited on before the title's CPU wrote it again
//! ([`crate::shadow::Shadow::shader_writes`] cuts it out).
//!
//! XMem notes the GPU protection of what the title allocates
//! ([`title_memory_gpu_readonly`], [`title_memory_gpu_writable`]); memory let
//! go drops its intervals ([`gpu_readonly_freed`]).
//!
//! `VICTORY_GPU_RO_GUARD` (on with the skip, `0` turns it off) keeps one such
//! range in [`GUARD_EVERY`] whole and looks at its compare: a changed piece
//! wholly inside read-only memory turns the skip off for the rest of the run
//! (`crate::host::ro_guard`). `VICTORY_GPU_RO_CHECK=1` notes the protections
//! but keeps every range whole, and warns of each such change.
//!
//! Port of Foxhound a22f620, 70abcab, 20ee694, 1cbf91b and d060d17
//! (readmet3xt-lab), themselves after VIctory-NVIDIA 62312dfda (Mikael
//! Järvinen) and 02a28cd4c (FIocker), GPL-3.0-or-later.

use std::sync::RwLock;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

/// Sorted, disjoint `[start, end)` intervals of title memory with a read-only
/// GPU protection (and neither `PAGE_GRAPHICS_READWRITE` nor
/// `_EXECUTE_READWRITE`).
static GPU_READONLY: RwLock<Vec<(u64, u64)>> = RwLock::new(Vec::new());

/// The lowest start and highest end in [`GPU_READONLY`] (both 0 when it is
/// empty): most declared ranges miss them all without taking the lock.
static BOUNDS: [AtomicU64; 2] = [const { AtomicU64::new(0) }; 2];

fn set_bounds(all: &[(u64, u64)]) {
    let (lo, hi) = match (all.first(), all.last()) {
        (Some(&(lo, _)), Some(&(_, hi))) => (lo, hi),
        _ => (0, 0),
    };
    BOUNDS[0].store(lo, Ordering::Relaxed);
    BOUNDS[1].store(hi, Ordering::Relaxed);
}

/// Whether `[start, end)` misses every interval, by the bounds alone.
fn misses_all(start: u64, end: u64) -> bool {
    end <= start || BOUNDS[1].load(Ordering::Relaxed) <= start || BOUNDS[0].load(Ordering::Relaxed) >= end
}

/// Whether what shaders are declared to write leaves out title memory with a
/// read-only GPU protection (`VICTORY_GPU_RO_SKIP=1`; off by default). Not
/// with [`gpu_ro_check`], which keeps the whole ranges to check them.
/// In a diagnostics build `VICTORY_AB=<seconds>,VICTORY_GPU_RO_SKIP` turns
/// it on and off while the title runs ([`gpu_ro_skip_now`]).
pub(crate) fn gpu_ro_skip() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| {
        let asked = std::env::var_os("VICTORY_GPU_RO_SKIP").is_some_and(|v| v == "1");
        #[cfg(feature = "diagnostics")]
        let asked = asked || crate::ab::bit("VICTORY_GPU_RO_SKIP").is_some();
        !gpu_ro_check() && asked
    })
}

/// Whether the compare of copies in the card's memory warns of changed
/// pieces in title memory with a read-only GPU protection
/// (`VICTORY_GPU_RO_CHECK=1`; off): a check that [`gpu_ro_skip`] leaves out
/// nothing shaders wrote.
pub(crate) fn gpu_ro_check() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| std::env::var_os("VICTORY_GPU_RO_CHECK").is_some_and(|v| v == "1"))
}

/// Whether GPU protections the title asks for are noted at all: with either
/// switch. Without them nothing is noted and nothing changes.
pub fn gpu_readonly_noted() -> bool {
    gpu_ro_skip() || gpu_ro_check()
}

/// `VICTORY_GPU_RO_GUARD` (on with [`gpu_ro_skip`], `0` turns it off): one
/// declared range in [`GUARD_EVERY`] that touches read-only memory is kept
/// whole, and the compare after its submission is looked at. A changed piece
/// wholly inside read-only memory turns the skip off for the rest of the run
/// ([`gpu_ro_guard_trip`]): only a range kept whole declares such a piece, so
/// a change there is a shader write into read-only memory. A changed piece
/// that straddles read-only and writable memory is counted apart and does not
/// trip it. Submissions recorded before a trip keep what they left out: the
/// guard bounds the loss, it cannot undo it.
pub(crate) fn gpu_ro_guard() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| gpu_ro_skip() && std::env::var_os("VICTORY_GPU_RO_GUARD").is_none_or(|v| v != "0"))
}

/// [`gpu_ro_guard`]: one range in this many is kept whole.
const GUARD_EVERY: u64 = 64;

/// [`gpu_ro_guard`] found a changed piece in read-only memory.
static GUARD_TRIPPED: AtomicBool = AtomicBool::new(false);

/// Since the start: ranges touching read-only memory seen by [`gpu_ro_guard`],
/// those of them kept whole, the guard's trips (0 or 1), and changed pieces
/// that straddle read-only and writable memory (not trips).
pub(crate) static GUARD_STATS: [AtomicU64; 4] = [const { AtomicU64::new(0) }; 4];

/// Bytes shaders were declared to write that [`gpu_ro_skip`] left out, since
/// the last frame-rate line.
pub(crate) static GPU_RO_LEFT: AtomicU64 = AtomicU64::new(0);

/// Whether the skip acts now: [`gpu_ro_skip`], and not turned off by
/// [`gpu_ro_guard`].
pub(crate) fn gpu_ro_skip_now() -> bool {
    if !gpu_ro_skip() || GUARD_TRIPPED.load(Ordering::Relaxed) {
        return false;
    }
    #[cfg(feature = "diagnostics")]
    if let Some(on) = crate::ab::pick("VICTORY_GPU_RO_SKIP") {
        return on;
    }
    true
}

/// Whether the compare after a submission is looked at for changed pieces in
/// read-only memory: [`gpu_ro_check`], or [`gpu_ro_guard`] until it trips.
pub(crate) fn gpu_ro_looked_at() -> bool {
    gpu_ro_check() || gpu_ro_guard() && !GUARD_TRIPPED.load(Ordering::Relaxed)
}

/// A changed piece in read-only memory was found with [`gpu_ro_guard`] on:
/// the skip is off for the rest of the run. True the first time (the caller
/// warns once).
pub(crate) fn gpu_ro_guard_trip() -> bool {
    if gpu_ro_check() || !gpu_ro_guard() {
        return false;
    }
    let first = !GUARD_TRIPPED.swap(true, Ordering::Relaxed);
    if first {
        GUARD_STATS[2].fetch_add(1, Ordering::Relaxed);
    }
    first
}

/// [`gpu_ro_guard`]: a changed piece that straddles read-only and writable
/// memory (counted, no trip).
pub(crate) fn gpu_ro_guard_straddle() {
    GUARD_STATS[3].fetch_add(1, Ordering::Relaxed);
}

/// [`gpu_ro_guard`]'s choice for a declared range that touches read-only
/// memory: true for one in [`GUARD_EVERY`] (kept whole).
pub(crate) fn guard_keeps_whole() -> bool {
    if !gpu_ro_guard() {
        return false;
    }
    let seen = GUARD_STATS[0].fetch_add(1, Ordering::Relaxed);
    let keep = seen.is_multiple_of(GUARD_EVERY);
    if keep {
        GUARD_STATS[1].fetch_add(1, Ordering::Relaxed);
    }
    keep
}

/// The title asked for `[at, at + len)` with a read-only GPU protection.
pub fn title_memory_gpu_readonly(at: usize, len: usize) {
    if len == 0 || !gpu_readonly_noted() {
        return;
    }
    let Some(end) = (at as u64).checked_add(len as u64) else {
        return;
    };
    let n = {
        let mut all = GPU_READONLY.write().unwrap_or_else(|e| e.into_inner());
        add(&mut all, at as u64, end);
        set_bounds(&all);
        all.len()
    };
    static NOTED: AtomicU64 = AtomicU64::new(0);
    let times = NOTED.fetch_add(1, Ordering::Relaxed) + 1;
    if times.is_power_of_two() {
        tracing::info!(
            "title memory with a read-only GPU protection noted {times} times, last {at:#x}+{len:#x}; {n} regions now (VICTORY_GPU_RO_SKIP)"
        );
    }
}

/// Puts `[from, to)` into the sorted, disjoint intervals `all`, merged with
/// those it touches or overlaps.
fn add(all: &mut Vec<(u64, u64)>, mut from: u64, mut to: u64) {
    let mut merged = Vec::with_capacity(all.len() + 1);
    let mut placed = false;
    for &(a, b) in all.iter() {
        if b < from {
            merged.push((a, b));
        } else if a > to {
            if !placed {
                merged.push((from, to));
                placed = true;
            }
            merged.push((a, b));
        } else {
            from = from.min(a);
            to = to.max(b);
        }
    }
    if !placed {
        merged.push((from, to));
    }
    *all = merged;
}

/// Cuts `[start, end)` out of the sorted, disjoint intervals `all`.
fn cut(all: &mut Vec<(u64, u64)>, start: u64, end: u64) {
    let mut next = Vec::with_capacity(all.len() + 1);
    for &(a, b) in all.iter() {
        if b <= start || a >= end {
            next.push((a, b));
        } else {
            if a < start {
                next.push((a, start));
            }
            if b > end {
                next.push((end, b));
            }
        }
    }
    *all = next;
}

/// The title asked for `[at, at + len)` with a writable GPU protection (or a
/// new reservation there): read-only intervals in it are cut out.
pub fn title_memory_gpu_writable(at: usize, len: usize) {
    if len == 0 || !gpu_readonly_noted() {
        return;
    }
    let start = at as u64;
    cut_gpu_readonly(start, start.saturating_add(len as u64));
}

fn cut_gpu_readonly(start: u64, end: u64) {
    if misses_all(start, end) {
        return;
    }
    let mut all = GPU_READONLY.write().unwrap_or_else(|e| e.into_inner());
    cut(&mut all, start, end);
    set_bounds(&all);
}

/// The title let go of `[at, at + len)`: read-only intervals in it are
/// forgotten. (`len` 0: the allocation at `at`, whose end the caller could
/// not find. Neighbouring allocations were merged into one interval when
/// noted, so the interval holding `at` is cut from `at` to its end: too much
/// cut only declares more written, never less.)
pub(crate) fn gpu_readonly_freed(at: usize, len: usize) {
    if !gpu_readonly_noted() {
        return;
    }
    let start = at as u64;
    if BOUNDS[1].load(Ordering::Relaxed) <= start {
        return;
    }
    let end = if len != 0 {
        start.saturating_add(len as u64)
    } else {
        let all = GPU_READONLY.read().unwrap_or_else(|e| e.into_inner());
        let i = all.partition_point(|&(_, b)| b <= start);
        match all.get(i) {
            Some(&(a, b)) if a <= start => b,
            _ => return,
        }
    };
    cut_gpu_readonly(start, end);
}

/// Whether `[start, start + len)` overlaps title memory with a read-only GPU
/// protection.
pub(crate) fn overlaps_gpu_readonly(start: u64, len: u64) -> bool {
    let end = start.saturating_add(len);
    if len == 0 || misses_all(start, end) {
        return false;
    }
    let all = GPU_READONLY.read().unwrap_or_else(|e| e.into_inner());
    let i = all.partition_point(|&(_, b)| b <= start);
    all.get(i).is_some_and(|&(a, _)| a < end)
}

/// Whether all of `[start, start + len)` lies in read-only intervals
/// ([`gpu_ro_guard`]'s trip: a piece no skipped range declares).
pub(crate) fn within_gpu_readonly(start: u64, len: u64) -> bool {
    gpu_writable_parts(start, len).is_some_and(|parts| parts.is_empty())
}

/// The parts of `[start, start + len)` shaders may write: `None` when no
/// read-only interval overlaps it (nothing to cut), else what is left (empty
/// when all of it is read-only).
pub(crate) fn gpu_writable_parts(start: u64, len: u64) -> Option<Vec<(u64, u64)>> {
    let end = start.saturating_add(len);
    if len == 0 || misses_all(start, end) {
        return None;
    }
    let all = GPU_READONLY.read().unwrap_or_else(|e| e.into_inner());
    writable_parts(&all, start, end)
}

fn writable_parts(all: &[(u64, u64)], start: u64, end: u64) -> Option<Vec<(u64, u64)>> {
    let mut i = all.partition_point(|&(_, b)| b <= start);
    if all.get(i).is_none_or(|&(a, _)| a >= end) {
        return None;
    }
    let mut out = Vec::new();
    let mut cursor = start;
    while let Some(&(a, b)) = all.get(i) {
        if a >= end {
            break;
        }
        if a > cursor {
            out.push((cursor, a));
        }
        cursor = cursor.max(b.min(end));
        if cursor >= end {
            break;
        }
        i += 1;
    }
    if cursor < end {
        out.push((cursor, end));
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn intervals_merge_and_cut() {
        let mut all = Vec::new();
        add(&mut all, 0x1000, 0x2000);
        add(&mut all, 0x3000, 0x4000);
        add(&mut all, 0x2000, 0x2800); // touches the first
        assert_eq!(all, [(0x1000, 0x2800), (0x3000, 0x4000)]);
        cut(&mut all, 0x1800, 0x3800);
        assert_eq!(all, [(0x1000, 0x1800), (0x3800, 0x4000)]);
        cut(&mut all, 0, u64::MAX);
        assert!(all.is_empty());
    }

    #[test]
    fn writable_parts_leave_out_read_only_memory() {
        let all = [(0x1000, 0x2000), (0x3000, 0x4000)];
        assert_eq!(writable_parts(&all, 0x4000, 0x5000), None, "misses all");
        assert_eq!(writable_parts(&all, 0x800, 0x3800), Some(vec![(0x800, 0x1000), (0x2000, 0x3000)]));
        assert_eq!(writable_parts(&all, 0x1100, 0x1200), Some(vec![]), "wholly read-only");
        assert_eq!(writable_parts(&all, 0x3800, 0x4800), Some(vec![(0x4000, 0x4800)]));
    }
}
