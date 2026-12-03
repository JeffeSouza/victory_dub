//! The compare's look at title memory with a read-only GPU protection
//! (`crate::gpu_ro`): `VICTORY_GPU_RO_CHECK=1` warns of each changed piece
//! there, and `VICTORY_GPU_RO_GUARD` (on with the skip) turns the skip off for
//! the rest of the run when a range it kept whole changed there. After
//! Foxhound 20ee694 and 1cbf91b, GPL-3.0-or-later.

use std::sync::atomic::{AtomicU64, Ordering};

use super::{CardPlan, torn};

impl CardPlan {
    /// The pieces the compare found changed (`differs`) that overlap title
    /// memory with a read-only GPU protection: shaders should not have
    /// written them, so leaving such memory out of declared writes loses
    /// nothing.
    pub(super) fn gpu_readonly_found(&self, differs: &[u32]) {
        if !crate::gpu_ro::gpu_ro_looked_at() {
            return;
        }
        let checking = crate::gpu_ro::gpu_ro_check();
        static WARNED: AtomicU64 = AtomicU64::new(0);
        for r in self.ranges.iter().filter(|r| !r.picked && r.compared) {
            let (base, len) = r.shadow.span();
            for p in 0..r.span.pieces {
                if !differs.get((r.at + p) as usize).is_some_and(|&d| torn::flagged(d)) {
                    continue;
                }
                let (from, to) = r.shadow.card_piece(&r.span, p);
                let at = base + from as u64;
                let n = (to - from) as u64;
                if !crate::gpu_ro::overlaps_gpu_readonly(at, n) {
                    continue;
                }
                if !checking {
                    // Only a piece wholly in read-only memory trips the guard
                    // (only a range kept whole declares one); a straddling
                    // piece is counted.
                    if !crate::gpu_ro::within_gpu_readonly(at, n) {
                        crate::gpu_ro::gpu_ro_guard_straddle();
                        continue;
                    }
                    if crate::gpu_ro::gpu_ro_guard_trip() {
                        tracing::warn!(
                            piece = format_args!("{at:#x}..{:#x}", at + n),
                            declared = format_args!("{:#x}..{:#x}", r.declared.0, r.declared.1),
                            copy = format_args!("{base:#x}+{len:#x}"),
                            "VICTORY_GPU_RO_GUARD: a range kept whole changed in memory with a read-only GPU protection: \
                             the skip of such memory is off for the rest of the run"
                        );
                    }
                    return;
                }
                let hit = WARNED.fetch_add(1, Ordering::Relaxed) + 1;
                if hit <= 16 || hit.is_power_of_two() {
                    tracing::warn!(
                        hit,
                        piece = format_args!("{at:#x}..{:#x}", at + n),
                        declared = format_args!("{:#x}..{:#x}", r.declared.0, r.declared.1),
                        copy = format_args!("{base:#x}+{len:#x}"),
                        "VICTORY_GPU_RO_CHECK: the compare found changed bytes in memory with a read-only GPU protection"
                    );
                }
            }
        }
    }
}

/// The frame-rate line's part: what the skip left out per frame, and once a
/// minute what the guard saw.
pub(super) fn report(frames: f64) {
    let left = crate::gpu_ro::GPU_RO_LEFT.swap(0, Ordering::Relaxed) as f64 / 1e6 / frames.max(1.0);
    if left > 0.0 {
        tracing::info!(
            "{left:.1} MB per frame declared written by shaders in memory with a read-only GPU protection, left out (VICTORY_GPU_RO_SKIP)"
        );
    }
    if !crate::gpu_ro::gpu_ro_guard() {
        return;
    }
    static AT: std::sync::Mutex<Option<std::time::Instant>> = std::sync::Mutex::new(None);
    let mut at = AT.lock().unwrap_or_else(|e| e.into_inner());
    if at.is_some_and(|t| t.elapsed() < std::time::Duration::from_secs(60)) {
        return;
    }
    *at = Some(std::time::Instant::now());
    let [seen, kept, trips, straddles] = crate::gpu_ro::GUARD_STATS.each_ref().map(|a| a.load(Ordering::Relaxed));
    tracing::info!(
        "the read-only skip's guard since the start (VICTORY_GPU_RO_GUARD): {seen} declared ranges touching read-only \
         memory, {kept} of them kept whole and checked, tripped {trips} times (the skip is {} now); straddles changed: \
         {straddles} (pieces partly read-only that changed: no trip)",
        if trips > 0 { "off" } else { "on" }
    );
}
