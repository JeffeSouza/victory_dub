//! Loops of constant trip count and packed 3D sample offsets, kept apart
//! from `lower.rs` for the repository's file-size limit.

use super::tests::{INSPECT_OFFSETS, S_ENDPGM, lower_with, root, texture_and_uav_tables};
use super::{Lowered, Parts, lower};
use crate::native::{HwStage, NativeProgram, RootType, StageIo};
use crate::{io, ir, resource, structure};

/// Lowers a pixel program of `words` (wave32, no inputs or outputs).
fn lower_pixel(words: &[u32]) -> Result<Lowered, crate::ShaderError> {
    let native = NativeProgram {
        stage: HwStage::Ps,
        wave64: false,
        vgprs: 8,
        layout: vec![],
        used: vec![],
        io: StageIo::Ps {
            inputs: vec![],
            input_addr: 0,
            db_shader_control: 0,
            patches: vec![],
        },
        code: words.iter().flat_map(|w| w.to_le_bytes()).collect(),
    };
    let p = ir::build(&native.code, false, 8).unwrap();
    let st = structure::structure(&p).unwrap();
    let res = resource::track(&p, &native.layout, native.stage, Some(&st))?;
    let io = io::raise(&p, &native).unwrap();
    lower(&Parts {
        native: &native,
        p: &p,
        st: &st,
        io: &io,
        res: &res,
        inputs: vec![],
        outputs: vec![],
        prims: vec![],
        mesh_stride: 0,
    })
}

/// `s_mov_b32 s2, 0`, then a loop adding 1 to s2 `adds` times an iteration
/// and leaving once `s_cmpk_eq_i32 s2, bound` (PS_IntegrateEnvBRDF
/// a467d848ace5810d's shape: four adds, 0x400).
fn counted_loop(adds: usize, bound: u16) -> Vec<u32> {
    let mut w = vec![0xBE82_0380]; // s_mov_b32 s2, 0
    w.extend(std::iter::repeat_n(0x8102_8102, adds)); // s_add_i32 s2, s2, 1
    w.push(0xB182_0000 | u32::from(bound)); // s_cmpk_eq_i32 s2, bound
    let back = -(adds as i16 + 2); // s_cbranch_scc0 to the first add
    w.extend([0xBF84_0000 | u32::from(back as u16), S_ENDPGM]);
    w
}

/// A pixel loop whose count the program fixes runs it in full, above the
/// pixel cap of 128: the 256 and 512 of PS_IntegrateEnvBRDF.
#[test]
fn a_loop_of_constant_trip_count_runs_every_iteration() {
    for (adds, bound, trips) in [(4, 0x400, 256), (2, 0x400, 512), (1, 0x100, 256), (1, 0x40, 128)] {
        let l = lower_pixel(&counted_loop(adds, bound)).unwrap();
        assert_eq!(l.loop_caps, [trips], "{adds} adds to {bound:#x}");
    }
    // Below the cap the cap stays.
    assert_eq!(lower_pixel(&counted_loop(1, 10)).unwrap().loop_caps, [128]);
    // Up to the ceiling (2^16) the loop's own count.
    assert_eq!(lower_pixel(&counted_loop(1, 0x7FFF)).unwrap().loop_caps, [0x7FFF]);
    // Never meeting the bound (2 at a time to an odd 0x401), or past the ceiling: the cap.
    assert_eq!(lower_pixel(&counted_loop(2, 0x401)).unwrap().loop_caps, [128]);
    let past = [
        0xBE82_0380, // s_mov_b32 s2, 0
        0x8102_8102, // s_add_i32 s2, s2, 1
        0xBF06_FF02, // s_cmp_eq_u32 s2, 0x10001
        0x0001_0001,
        0xBF84_FFFC, // s_cbranch_scc0 to the add
        S_ENDPGM,
    ];
    assert_eq!(lower_pixel(&past).unwrap().loop_caps, [128]);
    let mut at = past;
    at[3] = 0x0001_0000; // 2^16 exactly
    assert_eq!(lower_pixel(&at).unwrap().loop_caps, [1 << 16]);
}

/// A loop whose bound is data keeps the cap: read from a buffer, or from user data.
#[test]
fn a_loop_bounded_by_data_keeps_the_cap() {
    let from = |head: &[u32], cmp: u32| {
        let mut w = head.to_vec();
        w.extend([
            0xBE82_0380, // s_mov_b32 s2, 0
            0x8102_8102, // s_add_i32 s2, s2, 1
            cmp,
            0xBF84_FFFD, // s_cbranch_scc0 to the add
            S_ENDPGM,
        ]);
        w
    };
    // s_load_dword s3, s[0:1], 0; s_cmp_eq_u32 s2, s3
    let loaded = from(&[0xF400_00C0, 0xFA00_0000, 0xBF8C_C07F], 0xBF06_0302);
    let p = ir::build(&loaded.iter().flat_map(|w| w.to_le_bytes()).collect::<Vec<u8>>(), false, 8)
        .unwrap();
    let defs = super::trips::defs(&p);
    let header = p.blocks.iter().position(|b| b.preds.len() == 2).expect("a loop");
    let latch = p.blocks[header].preds.iter().copied().find(|&q| q >= header).unwrap();
    let entries: Vec<usize> = p.blocks[header].preds.iter().copied().filter(|&q| q != latch).collect();
    assert_eq!(super::trips::constant_trip(&p, &defs, header, latch, &entries), None);
    // A root constant (s0) as the bound, in compute: the compute cap.
    let constants = || vec![root(RootType::Constants, 0, 0)];
    let rooted = lower_with(&from(&[], 0xBF06_0002), constants(), vec![]).unwrap(); // s_cmp_eq_u32 s2, s0
    assert_eq!(rooted.loop_caps, [4096]);
    // The same loop to a constant in an SGPR (s_movk_i32 s3, 0x2000) runs it.
    let moved = lower_with(&from(&[0xB003_2000], 0xBF06_0302), constants(), vec![]).unwrap();
    assert_eq!(moved.loop_caps, [0x2000]);
    let moved = lower_pixel(&from(&[0xB003_0100], 0xBF06_0302)).unwrap();
    assert_eq!(moved.loop_caps, [256]);
}


/// Other counter shapes: counting down, a constant first operand, a signed compare; a counter
/// set again in the body keeps the cap.
#[test]
fn constant_trips_count_down_swap_and_compare_signed() {
    let caps = |w: &[u32]| lower_pixel(w).unwrap().loop_caps;
    let down = [
        0xBE82_03FF, // s_mov_b32 s2, 0x400
        0x0000_0400,
        0x8182_8402, // s_sub_i32 s2, s2, 4
        0xB202_0000, // s_cmpk_lg_i32 s2, 0
        0xBF85_FFFD, // s_cbranch_scc1 to the subtract
        S_ENDPGM,
    ];
    assert_eq!(caps(&down), [256]);
    let swapped = [
        0xBE82_0380, // s_mov_b32 s2, 0
        0x8102_8102, // s_add_i32 s2, s2, 1
        0xBF08_02FF, // s_cmp_gt_u32 0x100, s2
        0x0000_0100,
        0xBF85_FFFC, // s_cbranch_scc1 to the add
        S_ENDPGM,
    ];
    assert_eq!(caps(&swapped), [256]);
    let signed = |cmp: u32| {
        [
            0xB002_FE00, // s_movk_i32 s2, -512
            0x8102_8202, // s_add_i32 s2, s2, 2
            cmp,
            0xBF85_FFFD, // s_cbranch_scc1 to the add
            S_ENDPGM,
        ]
    };
    assert_eq!(caps(&signed(0xBF04_8002)), [256]); // s_cmp_lt_i32 s2, 0: 256 iterations
    assert_eq!(caps(&signed(0xBF0A_8002)), [128]); // s_cmp_lt_u32 s2, 0: one iteration
    let reset = [
        0xBE82_0380, // s_mov_b32 s2, 0
        0xBE82_0380, // s_mov_b32 s2, 0 (in the body)
        0x8102_8102, // s_add_i32 s2, s2, 1
        0xB182_0100, // s_cmpk_eq_i32 s2, 0x100
        0xBF84_FFFC, // s_cbranch_scc0 to the body's s_mov
        S_ENDPGM,
    ];
    assert_eq!(caps(&reset), [128]);
}

/// A sample whose packed offset comes from s2 (a root constant), or from
/// an instruction literal for the pixel shader's immediate-offset path.
/// Coordinates are independent constants; storing the sampled value keeps
/// the image access live without depending on a GPU or texture contents.
fn lower_sample_offsets(dim: u32, a16: bool, pixel: bool, offset: Option<u32>) {
    let mut words = vec![
        0xBE84_0300, 0xBE85_0380, // s[4:5] = texture/output table at s0
        0xBE86_0301, 0xBE87_0380, // s[6:7] = sampler table at s1
        0xF40C_0202, 0xFA00_0000, // texture descriptor to s[8:15]
        0xF408_0403, 0xFA00_0000, // sampler descriptor to s[16:19]
        0xF408_0502, 0xFA00_0040, // output descriptor to s[20:23]
    ];
    match offset {
        Some(word) => words.extend([0x7E00_02FF, word]), // v_mov_b32 v0, literal
        None => words.push(0x7E00_0202), // v_mov_b32 v0, s2
    }
    for reg in 1..=3u32 {
        // A16 packs two half coordinates per VGPR, after the whole offset word.
        let coords = if a16 { 0x3800_3800 } else { 0.5f32.to_bits() };
        words.extend([0x7E00_02FF | reg << 17, coords]);
    }
    let opcode = if pixel { 0x30 } else { 0x37 };
    words.extend([
        0xF000_0100 | opcode << 18 | dim << 3,
        0x0082_0A00 | u32::from(a16) << 30, // image_sample[_lz]_o v10, v0..., s8, s16
        0xE070_0000, 0x8005_0A00, // buffer_store_dword v10, off, s[20:23], 0
        S_ENDPGM,
    ]);
    let (mut layout, used) = texture_and_uav_tables();
    layout.push(root(RootType::Constants, 2, 2));
    if !pixel {
        lower_with(&words, layout, used).unwrap();
    } else {
        let native = NativeProgram {
            stage: HwStage::Ps,
            wave64: false,
            vgprs: 16,
            layout,
            used,
            io: StageIo::Ps {
                inputs: vec![],
                input_addr: 0,
                db_shader_control: 0,
                patches: vec![],
            },
            code: words.into_iter().flat_map(u32::to_le_bytes).collect(),
        };
        let p = ir::build(&native.code, false, 16).unwrap();
        let st = structure::structure(&p).unwrap();
        let res = resource::track(&p, &native.layout, native.stage, Some(&st)).unwrap();
        let io = io::raise(&p, &native).unwrap();
        lower(&Parts {
            native: &native, p: &p, st: &st, io: &io, res: &res,
            inputs: vec![], outputs: vec![], prims: vec![], mesh_stride: 0,
        }).unwrap();
    }
    assert!(INSPECT_OFFSETS.get().is_none());
}

fn inspect_computed_sample_offsets(m: &super::super::bitcode::Module, spatial: usize) {
    let samples: Vec<_> = m.call_args("dx.op.sampleLevel.f32").collect();
    assert_eq!(samples.len(), 1);
    let args = samples[0];
    // All three signed six-bit fields, including the limits, remain
    // independent. Reserved bits in each byte and bits 24..31 are ignored.
    for (packed, expected) in [
        (0x0000_0000, [0, 0, 0]),
        (0x003F_201F, [31, -32, -1]),
        (0x001F_3F20, [-32, -1, 31]),
        (0x0020_1F3F, [-1, 31, -32]),
        (0xFFFD_C2DD, [29, 2, -3]),
    ] {
        for (axis, &want) in expected.iter().enumerate().take(spatial) {
            assert_eq!(
                m.address_value(args[7 + axis], &[0, 0, packed]),
                Some(want as u32), "offset axis {axis}, packed {packed:#010x}",
            );
        }
        for &unused in &args[7 + spatial..10] {
            // An unused integer constant here is undef, rather than a
            // zero offset applied to an array slice or absent dimension.
            assert!(matches!(unused, super::super::bitcode::V::Const(_)));
            assert_eq!(m.int_value(unused), None);
        }
    }
}

#[test]
fn computed_3d_sample_offsets_keep_all_three_signed_fields() {
    for a16 in [false, true] {
        INSPECT_OFFSETS.set(Some(|m| inspect_computed_sample_offsets(m, 3)));
        lower_sample_offsets(2, a16, false, None);
    }
}

#[test]
fn sample_offsets_do_not_apply_to_array_slices() {
    for a16 in [false, true] {
        INSPECT_OFFSETS.set(Some(|m| inspect_computed_sample_offsets(m, 1)));
        lower_sample_offsets(4, a16, false, None);
        INSPECT_OFFSETS.set(Some(|m| inspect_computed_sample_offsets(m, 2)));
        lower_sample_offsets(5, a16, false, None);
    }
}

#[test]
fn pixel_3d_sample_offsets_make_all_three_in_range_fields_immediate() {
    for a16 in [false, true] {
        INSPECT_OFFSETS.set(Some(|m| {
            let samples: Vec<_> = m.call_args("dx.op.sample.f32").collect();
            assert_eq!(samples.len(), 1);
            let offsets: Vec<_> = samples[0][7..10].iter().map(|&v| m.int_value(v)).collect();
            assert_eq!(offsets, [Some(-3), Some(2), Some(-1)]);
        }));
        lower_sample_offsets(2, a16, true, Some(0x003F_023D));
    }
}
