//! `VICTORY_RDNA_WAVE32=1` (off by default; after Vesper's `rdna_wave32`, 58137bb, GPL-3.0): on
//! an RDNA host, a console wave64 compute program whose cross-lane code stays
//! inside 32-lane halves (DPP rows, `ds_swizzle`, `v_permlane16`) runs exactly
//! in waves of 32, as it already does on a 32-lane host, instead of declaring
//! `WaveSize(64)`. Moved out of `lower.rs`, which is near the policy's size cap.

/// Whether the switch is on and the host is an RDNA card.
pub(in crate::emit) fn rdna_wave32_on() -> bool {
    #[cfg(test)]
    if let Some(on) = TEST_RDNA_WAVE32.get() {
        return on;
    }
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    let on = *ON.get_or_init(|| std::env::var_os("VICTORY_RDNA_WAVE32").is_some_and(|v| v == "1"));
    on && super::HOST_RDNA.load(std::sync::atomic::Ordering::Relaxed)
}

#[cfg(test)]
thread_local! {
    /// A test's choice for [`rdna_wave32_on`], for its thread only.
    pub(super) static TEST_RDNA_WAVE32: std::cell::Cell<Option<bool>> = const { std::cell::Cell::new(None) };
}

#[cfg(test)]
mod tests {
    use super::super::tests::{S_ENDPGM, lower_wave};
    use super::TEST_RDNA_WAVE32;

    /// A one-thread wave64 program with LDS: declared `WaveSize(64)` on an
    /// RDNA host, run in waves of 32 with the switch; one reading a lane mask
    /// across halves (`v_mbcnt`) keeps its 64 lanes.
    #[test]
    fn wave64_programs_within_halves_run_in_waves_of_32() {
        let plain = [S_ENDPGM];
        let mbcnt = [0xD765_0000, 0x0001_00C1, S_ENDPGM]; // v_mbcnt_lo_u32_b32 v0, -1, 0
        let was_wave = super::super::TEST_HOST_WAVE.replace(Some(64));
        let was = TEST_RDNA_WAVE32.replace(Some(false));
        let size = |words: &[u32]| lower_wave(words, vec![], vec![], true).unwrap().wave_size;
        assert_eq!(size(&plain), Some(64));
        TEST_RDNA_WAVE32.set(Some(true));
        assert_eq!(size(&plain), Some(32));
        assert_eq!(size(&mbcnt), Some(64));
        TEST_RDNA_WAVE32.set(was);
        super::super::TEST_HOST_WAVE.set(was_wave);
    }
}
