//! A host list's D3D12 list, with barrier calls joined
//! (`VICTORY_JOIN_BARRIERS=1`; off by default; A/B-able with
//! `VICTORY_AB=<s>,VICTORY_JOIN_BARRIERS`).
//!
//! The state changes the host asks for (`crate::list::ensure_state`, the
//! aliasing before a texture's first upload) and the title's own barriers
//! wait here instead of going to the list at once; they go, in the order
//! they were asked for, in one call, at the next use of the list for
//! anything else. Every use goes through [`Rec`]'s `Deref`, so nothing is
//! recorded before a barrier asked for earlier. In a replay of capture
//! replay5 joining the calls that had no work between them saved 2.4 ms of
//! 79.5 (2,490 calls joined, 1,619 of them a texture's state change after
//! its upload followed by the next texture's aliasing).

use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};

use windows::Win32::Graphics::Direct3D12::*;

/// Whether barriers are held now (`VICTORY_JOIN_BARRIERS=1`, or its phase
/// of `VICTORY_AB`).
pub(crate) fn on() -> bool {
    #[cfg(feature = "diagnostics")]
    if let Some(on) = crate::ab::pick("VICTORY_JOIN_BARRIERS") {
        return on;
    }
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| std::env::var_os("VICTORY_JOIN_BARRIERS").is_some_and(|v| v == "1"))
}

/// Barriers held. Their resources are borrowed: the list's states hold the
/// textures (`HostList::transition`), and the title's barriers name what
/// the title keeps alive until the list has run.
struct Held(Vec<D3D12_RESOURCE_BARRIER>);

// SAFETY: borrowed interface pointers of free-threaded objects.
unsafe impl Send for Held {}

/// Whether scoped D3D12 UAV barriers & read-to-read buffer barrier elision
/// are active (`VICTORY_SCOPED_BARRIERS=1`, off by default). Replaces global
/// `UAV(NULL)` full-GPU pipeline flushes with resource-scoped UAV barriers
/// whenever the target host buffer is known. Off by default: on, the title's
/// air scattering flickers in strong colours looking towards the sun (a pass
/// reads what another has not finished writing), and an RX 6600 measured no
/// faster with it.
pub(crate) fn scoped_barriers() -> bool {
    // (The tests cover the scoped path itself.)
    if cfg!(test) {
        return true;
    }
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| std::env::var_os("VICTORY_SCOPED_BARRIERS").is_some_and(|v| v == "1"))
}

/// Since the last frame-rate line: barrier calls asked for while held, and
/// calls made of them.
pub(crate) static STATS: [std::sync::atomic::AtomicU64; 2] = [const { std::sync::atomic::AtomicU64::new(0) }; 2];

/// Breakdown of scoped/elided UAV barriers since the last frame-rate line:
/// `[0] scoped_buf_uav`, `[1] skipped_read_buf`, `[2] global_uav_fallback`,
/// `[3] barrier_groups`, `[4] pipeline_sync`, `[5] pipeline_sync_scoped`,
/// `[6] groups_skipped`, `[7] groups_scoped`, `[8] groups_enh_global`,
/// `[9] groups_fallback`, `[10] groups_enh_buf`.
pub(crate) static SCOPED_STATS: [std::sync::atomic::AtomicU64; 11] = [const { std::sync::atomic::AtomicU64::new(0) }; 11];

pub(crate) struct Rec {
    list: ID3D12GraphicsCommandList,
    any: AtomicBool,
    held: Mutex<Held>,
}

impl Rec {
    pub(crate) fn new(list: ID3D12GraphicsCommandList) -> Self {
        Self { list, any: AtomicBool::new(false), held: Mutex::new(Held(Vec::new())) }
    }

    /// Records `barriers` now, or holds them for the next use of the list.
    ///
    /// # Safety
    /// As `ResourceBarrier`'s: an open list, live resources.
    pub(crate) unsafe fn barriers(&self, barriers: &[D3D12_RESOURCE_BARRIER]) {
        if barriers.is_empty() {
            return;
        }
        if !on() {
            // (What was held while it was on goes first.)
            if self.any.load(Relaxed) {
                self.flush();
            }
            // SAFETY: the caller's.
            unsafe { self.list.ResourceBarrier(barriers) };
            return;
        }
        let mut held = self.held.lock().unwrap_or_else(|e| e.into_inner());
        // A resource whose state changes again: what is held goes first, so
        // that no call holds two changes of one resource.
        if barriers.iter().filter_map(named).any(|r| held.0.iter().filter_map(named).any(|h| h == r)) {
            // SAFETY: as in `flush`.
            unsafe { self.list.ResourceBarrier(&held.0) };
            held.0.clear();
            STATS[1].fetch_add(1, Relaxed);
        }
        // SAFETY: a plain copy of the descriptions; nothing is released
        // through them (their pointers are borrowed, `ManuallyDrop`).
        // Deduplicate consecutive identical UAV barriers (or any UAV barrier
        // when a global UAV(NULL) is already pending in the same held batch
        // with zero draw/dispatch/copy work in between).
        let mut has_global_uav = held.0.iter().any(|b| uav_resource(b) == Some(0));
        for b in barriers {
            if let Some(uav_ptr) = uav_resource(b) {
                if has_global_uav {
                    continue;
                }
                if uav_ptr == 0 {
                    has_global_uav = true;
                } else if held.0.iter().any(|h| uav_resource(h) == Some(uav_ptr)) {
                    continue;
                }
            }
            held.0.push(unsafe { std::ptr::read(b) });
        }
        STATS[0].fetch_add(1, Relaxed);
        self.any.store(!held.0.is_empty(), Relaxed);
    }

    /// What is held goes to the list, in one call.
    fn flush(&self) {
        let mut held = self.held.lock().unwrap_or_else(|e| e.into_inner());
        self.any.store(false, Relaxed);
        if held.0.is_empty() {
            return;
        }
        // SAFETY: the barriers were asked for on this open list, in order;
        // their resources are alive (`Held`).
        unsafe { self.list.ResourceBarrier(&held.0) };
        held.0.clear();
        STATS[1].fetch_add(1, Relaxed);
    }
}

/// If `b` is a UAV barrier, returns `Some(0)` for global `UAV(NULL)` or
/// `Some(raw_ptr)` for a resource-scoped UAV barrier; `None` otherwise.
fn uav_resource(b: &D3D12_RESOURCE_BARRIER) -> Option<usize> {
    if b.Type != D3D12_RESOURCE_BARRIER_TYPE_UAV {
        return None;
    }
    // SAFETY: `b.Type == D3D12_RESOURCE_BARRIER_TYPE_UAV`; borrowed pointer read.
    unsafe {
        let p = b.Anonymous.UAV.pResource.as_ref();
        Some(p.map_or(0, |r| windows::core::Interface::as_raw(r) as usize))
    }
}

/// The resource a state change or aliasing names (its interface pointer).
fn named(b: &D3D12_RESOURCE_BARRIER) -> Option<usize> {
    // SAFETY: the union's member is the one `Type` says; a pointer read.
    unsafe {
        let p: Option<&ID3D12Resource> = match b.Type {
            D3D12_RESOURCE_BARRIER_TYPE_TRANSITION => b.Anonymous.Transition.pResource.as_ref(),
            D3D12_RESOURCE_BARRIER_TYPE_ALIASING => b.Anonymous.Aliasing.pResourceAfter.as_ref(),
            _ => None,
        };
        p.map(|r| windows::core::Interface::as_raw(r) as usize)
    }
}

impl std::ops::Deref for Rec {
    type Target = ID3D12GraphicsCommandList;

    /// The list, with what is held recorded first.
    fn deref(&self) -> &ID3D12GraphicsCommandList {
        if self.any.load(Relaxed) {
            self.flush();
        }
        &self.list
    }
}

/// For the frame-rate line.
pub(crate) fn line(frames: f64) {
    let [asked, made] = [0, 1].map(|i| STATS[i].swap(0, Relaxed) as f64 / frames);
    if asked > 0.0 {
        tracing::info!(
            "barrier calls per frame (VICTORY_JOIN_BARRIERS): {asked:.0} asked for, {made:.0} made of them"
        );
    }
    let [scoped, skipped, fallback, groups, syncs, sync_scoped, g_skip, g_scoped, g_enh, g_fb, g_enh_buf] =
        [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10].map(|i| SCOPED_STATS[i].swap(0, Relaxed) as f64 / frames);
    if scoped + skipped + fallback + groups + syncs > 0.0 {
        tracing::info!(
            "scoped barriers per frame (VICTORY_SCOPED_BARRIERS={}): legacy [{scoped:.0} scoped, {skipped:.0} read-only skip, {fallback:.0} fallback] | enhanced groups {groups:.0} -> [{g_skip:.0} skipped, {g_enh_buf:.0} enhanced buf, {g_scoped:.0} scoped UAV, {g_enh:.0} enhanced global, {g_fb:.0} fallback] | syncs {syncs:.0} ({sync_scoped:.0} scoped)",
            u8::from(scoped_barriers())
        );
    }
}
