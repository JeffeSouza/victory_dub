//! Narrower memory fences at the title's group barriers
//! (`VICTORY_NARROW_BARRIER=1`, off by default; after Vesper's
//! `compute_barrier_modes`, 58137bb, GPL-3.0). A console `s_barrier` becomes a DXIL barrier
//! with a fence over the group's shared memory, and – in a program that
//! writes UAVs anywhere – a device-wide UAV fence as well (mode `1 | 2 | 8`).
//! Here each barrier gets the fence its own place needs, found from the
//! program's flow and the waits the console compiler put before it: none
//! for UAVs where no write is pending or no UAV access follows (`1 | 8`),
//! a group-wide one where the pending writes are plain stores of a program
//! without atomics or coherent memory (`1 | 4 | 8`), the device-wide one
//! otherwise (`1 | 2 | 8`). Moved out of `lower.rs`, which is near the
//! policy's size cap.

use std::collections::HashMap;

use crate::gfx10::Fields;
use crate::ir::Inst;

use super::{Lower, Site};

/// Whether barriers get the narrower fences (`VICTORY_NARROW_BARRIER=1`).
pub(in crate::emit) fn narrow_barrier_on() -> bool {
    #[cfg(test)]
    if let Some(on) = TEST_NARROW_BARRIER.get() {
        return on;
    }
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| std::env::var_os("VICTORY_NARROW_BARRIER").is_some_and(|v| v == "1"))
}

#[cfg(test)]
thread_local! {
    /// A test's choice for [`narrow_barrier_on`], for its thread only.
    pub(super) static TEST_NARROW_BARRIER: std::cell::Cell<Option<bool>> = const { std::cell::Cell::new(None) };
    /// The modes of the barriers lowered on this thread, for a test.
    pub(super) static SEEN: std::cell::RefCell<Vec<u32>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// Wait-counter flags decoded directly from console machine code.
mod wait {
    pub const VM: u8 = 1;
    pub const VS: u8 = 2;
    pub const LGKM: u8 = 4;
    pub const EXP: u8 = 8;
}

/// Scans machine instructions to recover preceding `s_waitcnt*` flags by byte offset.
fn wait_flags_by_offset(code: &[u8], wave64: bool) -> (bool, HashMap<usize, u8>) {
    let mut has_any = false;
    let mut out = HashMap::new();
    let Ok(list) = crate::gfx10::decode(code) else {
        return (false, out);
    };
    let mut pending = 0u8;
    for machine in list {
        let Some(name) = machine.name() else {
            pending = 0;
            continue;
        };
        let fields = machine.fields(wave64);
        let bits = match name {
            "s_waitcnt" => match fields {
                Fields::Sopp { imm } => {
                    let vm = (imm & 0xF) | ((imm >> 14) << 4);
                    let exp = (imm >> 4) & 7;
                    let lgkm = (imm >> 8) & 0x3F;
                    let mut w = 0u8;
                    if vm != 0x3F {
                        w |= wait::VM;
                    }
                    if exp != 7 {
                        w |= wait::EXP;
                    }
                    if lgkm != 0x3F {
                        w |= wait::LGKM;
                    }
                    w
                }
                _ => 0,
            },
            "s_waitcnt_vscnt" => match fields {
                Fields::Sop { imm: Some(imm), .. } if (imm & 0x3F) != 0x3F => wait::VS,
                _ => 0,
            },
            "s_waitcnt_vmcnt" => match fields {
                Fields::Sop { imm: Some(imm), .. } if (imm & 0x3F) != 0x3F => wait::VM,
                _ => 0,
            },
            "s_waitcnt_lgkmcnt" => match fields {
                Fields::Sop { imm: Some(imm), .. } if (imm & 0x3F) != 0x3F => wait::LGKM,
                _ => 0,
            },
            "s_waitcnt_expcnt" => match fields {
                Fields::Sop { imm: Some(imm), .. } if (imm & 7) != 7 => wait::EXP,
                _ => 0,
            },
            "s_wait_idle" => wait::VM | wait::VS | wait::LGKM | wait::EXP,
            _ => 0,
        };
        if bits != 0 {
            has_any = true;
            pending |= bits;
        } else if pending != 0 {
            out.insert(machine.offset, pending);
            pending = 0;
        }
    }
    (has_any, out)
}

impl Lower<'_> {
    /// The fence of each `s_barrier` (`barrier_modes`), from the UAV
    /// writes pending where it stands and the UAV accesses after it.
    pub(in crate::emit) fn compute_barrier_modes(&mut self) {
        let p = self.x.p;
        if !p
            .blocks
            .iter()
            .flat_map(|b| &b.insts)
            .any(|i| i.name() == "s_barrier")
        {
            return;
        }
        let (has_waitcnt, wait_map) =
            wait_flags_by_offset(&self.x.native.code, self.x.native.wave64);
        let inst_wait = |i: &Inst| wait_map.get(&i.machine.offset).copied().unwrap_or(0);
        let is_uav_write = |i: &Inst| match &i.fields {
            Fields::Image { .. } | Fields::Buffer { .. } => {
                i.name().contains("store") || i.name().contains("atomic")
            }
            Fields::Flat { .. } => {
                i.name().starts_with("global_")
                    && (i.name().contains("store") || i.name().contains("atomic"))
            }
            Fields::Smem { .. } => i.name().contains("_store_"),
            _ => false,
        };
        let is_cache_op = |i: &Inst| {
            matches!(
                i.name(),
                "buffer_wbl2"
                    | "buffer_gl0_inv"
                    | "buffer_gl1_inv"
                    | "s_gl1_inv"
                    | "s_dcache_wb"
                    | "s_dcache_inv"
            )
        };
        let is_uav_global_write = |i: &Inst| {
            if is_cache_op(i) || i.name().contains("atomic") {
                return true;
            }
            match &i.fields {
                Fields::Image { cache, .. }
                | Fields::Buffer { cache, .. }
                | Fields::Flat { cache, .. }
                | Fields::Smem { cache, .. } => cache.glc || cache.slc,
                _ => false,
            }
        };
        let is_uav_op = |i: &Inst| {
            is_uav_write(i)
                || is_cache_op(i)
                || match &i.fields {
                    Fields::Image { .. } => {
                        !matches!(i.name(), "image_get_resinfo" | "image_get_lod")
                    }
                    Fields::Buffer { .. } => true,
                    Fields::Flat { .. } => i.name().starts_with("global_"),
                    Fields::Smem { .. } => {
                        i.name().contains("_load_") || i.name().contains("_store_")
                    }
                    _ => false,
                }
        };
        let is_vmem_wait = |i: &Inst| (inst_wait(i) & (wait::VM | wait::VS)) != 0 || is_cache_op(i);

        let n = p.blocks.len();
        let has_any_atomic = p
            .blocks
            .iter()
            .flat_map(|b| &b.insts)
            .any(|i| is_uav_write(i) && i.name().contains("atomic"));
        let allow_tg_only =
            !has_any_atomic && !crate::spill::is_spilled(self.x.native) && self.coherent.is_empty();
        let group_sync = crate::emit::group_sync();

        let block_uav_op: Vec<bool> = p
            .blocks
            .iter()
            .map(|blk| blk.insts.iter().any(is_uav_op))
            .collect();
        let mut uav_after_out = vec![false; n];
        let mut changed = true;
        while changed {
            changed = false;
            for b in (0..n).rev() {
                let mut out = false;
                for s in p.blocks[b].exit.successors() {
                    if block_uav_op[s] || uav_after_out[s] {
                        out = true;
                        break;
                    }
                }
                if out && !uav_after_out[b] {
                    uav_after_out[b] = true;
                    changed = true;
                }
            }
        }

        let is_smem_store =
            |i: &Inst| matches!(&i.fields, Fields::Smem { .. }) && i.name().contains("_store_");
        const BIT_WRITTEN: u8 = 1;
        const BIT_WAITED: u8 = 2;
        const BIT_GLOBAL: u8 = 4;
        const BIT_SMEM_WRITTEN: u8 = 8;
        const BIT_SMEM_WAITED: u8 = 16;
        let mut state_in = vec![0u8; n];
        let mut state_out = vec![0u8; n];
        let step = |b: usize, mut st: u8, mut record: Option<&mut HashMap<Site, u8>>| -> u8 {
            let full_sync_block = !self.no_barrier.contains(&b)
                && match group_sync {
                    0 => false,
                    1 => !self.fence_only.contains(&b),
                    _ => true,
                };
            for (i, inst) in p.blocks[b].insts.iter().enumerate() {
                if (st & BIT_WRITTEN) != 0 && is_vmem_wait(inst) {
                    st |= BIT_WAITED;
                    if is_cache_op(inst) {
                        st |= BIT_GLOBAL;
                    }
                }
                // Scalar stores (`s_store_*` / `s_buffer_store_*`) complete on
                // `lgkmcnt`, not `vmcnt`/`vscnt`.
                if (st & BIT_SMEM_WRITTEN) != 0
                    && ((inst_wait(inst) & wait::LGKM) != 0 || is_cache_op(inst))
                {
                    st |= BIT_SMEM_WAITED;
                }
                if inst.name() == "s_barrier" {
                    if let Some(rec) = record.as_deref_mut() {
                        rec.insert((b, i), st);
                    }
                    if full_sync_block {
                        if has_waitcnt && inst_wait(inst) == wait::LGKM {
                            // `lgkmcnt` only drains scalar/LDS stores; preserve any
                            // pending VMEM UAV write bits for the next VMEM barrier.
                            st &= !(BIT_SMEM_WRITTEN | BIT_SMEM_WAITED);
                        } else {
                            st = 0;
                        }
                    }
                }
                if is_uav_write(inst) {
                    if is_smem_store(inst) {
                        st |= BIT_SMEM_WRITTEN;
                    } else {
                        st |= BIT_WRITTEN;
                    }
                    if is_uav_global_write(inst) {
                        st |= BIT_GLOBAL;
                    }
                }
            }
            st
        };

        let mut changed = true;
        while changed {
            changed = false;
            for b in 0..n {
                let mut inn = 0u8;
                for &pred in &p.blocks[b].preds {
                    inn |= state_out[pred];
                }
                let out = step(b, inn, None);
                if inn != state_in[b] || out != state_out[b] {
                    state_in[b] = inn;
                    state_out[b] = out;
                    changed = true;
                }
            }
        }

        let mut at_barrier = HashMap::new();
        for b in 0..n {
            step(b, state_in[b], Some(&mut at_barrier));
        }

        for ((b, i), st) in at_barrier {
            let uav_after = uav_after_out[b] || p.blocks[b].insts[i + 1..].iter().any(is_uav_op);
            let inst = &p.blocks[b].insts[i];
            let vmem_needs_fence = (st & BIT_WRITTEN) != 0
                && (!has_waitcnt || (st & BIT_WAITED) != 0 || inst_wait(inst) != wait::LGKM);
            let smem_needs_fence = (st & BIT_SMEM_WRITTEN) != 0
                && (!has_waitcnt
                    || (st & BIT_SMEM_WAITED) != 0
                    || (inst_wait(inst) & wait::LGKM) != 0);
            let needs_uav_fence = uav_after && (vmem_needs_fence || smem_needs_fence);
            let mode = if !needs_uav_fence {
                1 | 8
            } else if allow_tg_only && (st & BIT_GLOBAL) == 0 {
                1 | 4 | 8
            } else {
                1 | 2 | 8
            };
            self.barrier_modes.insert((b, i), mode);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::{S_ENDPGM, lower_with, root};
    use super::{SEEN, TEST_NARROW_BARRIER};
    use crate::native::{ResourceType, RootType, UsedResource};

    const S_BARRIER: u32 = 0xBF8A_0000;
    const S_WAITCNT_LGKM0: u32 = 0xBF8C_C07F;
    const S_WAITCNT_VM0: u32 = 0xBF8C_3F70;

    /// The modes of the barriers of `words` (a program writing a UAV), with
    /// the switch as `on` says.
    fn modes(words: &[u32], on: bool) -> Vec<u32> {
        let used = vec![UsedResource {
            kind: ResourceType::Uav,
            root: RootType::Table,
            table_offset_dwords: 0,
            lower_bound: 0,
            stride: 4,
            dwords: 4,
            user_data: 0,
            slot: 0,
        }];
        let was = TEST_NARROW_BARRIER.replace(Some(on));
        SEEN.with_borrow_mut(Vec::clear);
        lower_with(words, vec![root(RootType::Table, 0, 0)], used).unwrap();
        TEST_NARROW_BARRIER.set(was);
        SEEN.take()
    }

    /// A UAV store with no wait for it before the barrier needs no UAV fence
    /// there; one waited for, read after it, a group-wide one; without the
    /// switch, the device-wide fence of a program writing UAVs.
    #[test]
    fn each_barrier_gets_the_fence_its_place_needs() {
        let pre = [
            0xBE84_0300, // s_mov_b32 s4, s0
            0xBE85_0380, // s_mov_b32 s5, 0
            0xF408_0202,
            0xFA00_0000, // s_load_dwordx4 s[8:11], s[4:5], null
        ];
        let store = [0xE070_0000, 0x8002_0100]; // buffer_store_dword v1, v0, s[8:11], 0
        let load = [0xE030_0000, 0x8002_0100]; // buffer_load_dword v1, v0, s[8:11], 0
        let ds_write = [0xD834_0000, 0x0000_0100]; // ds_write_b32 v0, v1
        let ds_read = [0xD8D8_0000, 0x0200_0000]; // ds_read_b32 v2, v0
        let lds_only: Vec<u32> = [
            &pre[..],
            &store,
            &ds_write,
            &[S_WAITCNT_LGKM0, S_BARRIER],
            &ds_read,
            &load,
            &[S_ENDPGM],
        ]
        .concat();
        let waited: Vec<u32> = [
            &pre[..],
            &store,
            &[S_WAITCNT_VM0, S_BARRIER],
            &load,
            &[S_ENDPGM],
        ]
        .concat();
        assert_eq!(modes(&lds_only, true), [1 | 8]);
        assert_eq!(modes(&waited, true), [1 | 4 | 8]);
        assert_eq!(modes(&lds_only, false), [1 | 2 | 8]);
    }
}
