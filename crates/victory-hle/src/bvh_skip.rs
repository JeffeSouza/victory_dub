//! `VICTORY_BVH_SKIP=1` (off by default, never active when `VICTORY_BVH_BUILDER=1`):
//! when ray tracing is off, the three command-list recording calls of
//! `XboxBvhBuilder.dll` (Build / Copy / Rehydrate) return immediately instead of
//! recording ~2,500 compute dispatches per frame that the GPU layer only drops.
//!
//! Constructor, destructor, `GetRaytracingAccelerationStructurePrebuildInfo` and
//! `Set64BitMortonCodes` remain untouched so the title's allocations and queries
//! behave identically.

use std::sync::OnceLock;
use std::sync::atomic::{AtomicU64, Ordering};

/// The builder's DLL as the executable imports it.
pub const DLL: &str = "XboxBvhBuilder.dll";

static SKIPPED_CALLS: AtomicU64 = AtomicU64::new(0);

fn enabled() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| {
        let rt_on = std::env::var("VICTORY_BVH_BUILDER")
            .ok()
            .is_some_and(|v| v.trim() == "1");
        if rt_on {
            return false;
        }
        std::env::var("VICTORY_BVH_SKIP")
            .ok()
            .is_some_and(|v| v.trim() == "1")
    })
}

fn match_stub(name: &str) -> Option<usize> {
    let stripped = name.strip_prefix('?')?;
    if stripped.starts_with("BuildRaytracingAccelerationStructureBatched2X@") {
        Some(skip_build as *const () as usize)
    } else if stripped.starts_with("CopyRaytracingAccelerationStructure@") {
        Some(skip_copy as *const () as usize)
    } else if stripped.starts_with("RehydrateRaytracingAccelerationStructureBatched2X@") {
        Some(skip_rehydrate as *const () as usize)
    } else {
        None
    }
}

/// For [`DLL`]'s import `name` bound to `original`: a fast no-op stub when
/// `VICTORY_BVH_SKIP=1` (and `VICTORY_BVH_BUILDER != 1`).
pub fn wrap(name: &str, original: usize) -> Option<usize> {
    if !enabled() || original == 0 {
        return None;
    }
    let stub = match_stub(name)?;
    tracing::info!(name, "bvh-skip: wrapped recording call (VICTORY_BVH_SKIP=1)");
    Some(stub)
}

extern "C" fn skip_build(_this: *mut u8, _list: *mut u8, _count: u32, _descs: *const u8) {
    SKIPPED_CALLS.fetch_add(1, Ordering::Relaxed);
}

extern "C" fn skip_copy(
    _this: *mut u8,
    _list: *mut u8,
    _dst: u64,
    _src: u64,
    _mode: u32,
) {
    SKIPPED_CALLS.fetch_add(1, Ordering::Relaxed);
}

extern "C" fn skip_rehydrate(
    _this: *mut u8,
    _list: *mut u8,
    _count: u32,
    _descs: *const u8,
    _extra: *const u64,
) -> i32 {
    SKIPPED_CALLS.fetch_add(1, Ordering::Relaxed);
    0 // S_OK
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matches_only_the_three_recording_calls() {
        assert!(match_stub(
            "?BuildRaytracingAccelerationStructureBatched2X@XboxBvhBuilder@@QEAAXPEAUID3D12GraphicsCommandList6@@IPEBUD3D12XBOX_BUILD_RAYTRACING_ACCELERATION_STRUCTURE_BATCHED_DESC2@@@Z"
        ).is_some());
        assert!(match_stub(
            "?CopyRaytracingAccelerationStructure@XboxBvhBuilder@@QEAAXPEAUID3D12GraphicsCommandList4@@_K1W4D3D12_RAYTRACING_ACCELERATION_STRUCTURE_COPY_MODE@@@Z"
        ).is_some());
        assert!(match_stub(
            "?RehydrateRaytracingAccelerationStructureBatched2X@XboxBvhBuilder@@QEAAJPEAUID3D12GraphicsCommandList8@@IPEBUD3D12_BUILD_RAYTRACING_ACCELERATION_STRUCTURE_DESC@@PEB_K@Z"
        ).is_some());

        // Non-recording exports must stay untouched.
        assert!(match_stub("??0XboxBvhBuilder@@QEAA@PEAUID3D12Device11@@_N@Z").is_none());
        assert!(match_stub("??1XboxBvhBuilder@@QEAA@XZ").is_none());
        assert!(match_stub(
            "?GetRaytracingAccelerationStructurePrebuildInfo@XboxBvhBuilder@@QEAAXPEBUD3D12_BUILD_RAYTRACING_ACCELERATION_STRUCTURE_INPUTS@@PEBUD3D12XBOX_XDXR_STREAM_DESC@@PEAUD3D12_RAYTRACING_ACCELERATION_STRUCTURE_PREBUILD_INFO@@@Z"
        ).is_none());
        assert!(match_stub("?Set64BitMortonCodes@XboxBvhBuilder@@QEAAX_N@Z").is_none());
    }
}
