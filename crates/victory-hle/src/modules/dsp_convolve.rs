//! Partitioned frequency-domain convolution for the console's audio DSP,
//! kept host-independent so its arithmetic is covered on every platform.
//!
//! The console hands the impulse response to `XDspActivate` already in its
//! frequency-domain layout: a run of complex (real, imaginary) float pairs,
//! split into filter blocks of `blockFrameCount` pairs each. A stereo IR
//! holds one such run per channel. Each block is the spectrum of one
//! time-domain slice of the filter; a real slice of `block` samples has
//! `block + 1` unique bins of a `2 * block` point FFT, of which the console
//! stores the first `block` (the Nyquist bin is dropped). The missing half
//! is reconstructed by conjugate symmetry before an inverse transform.
//!
//! Spectra are stored in Structure-of-Arrays (SoA) `(re, im)` buffers with
//! precomputed bit-reversal pairs and stage-contiguous twiddle tables, enabling
//! zero-allocation runtime-dispatched AVX2+FMA 8-wide butterflies and complex
//! multiply-accumulates per DSP block.

const TAU: f32 = std::f32::consts::TAU;

/// Contiguous Structure-of-Arrays complex buffer (`re.len() == im.len()`).
#[derive(Clone, Debug)]
struct Spectrum {
    re: Vec<f32>,
    im: Vec<f32>,
}

impl Spectrum {
    fn zeros(len: usize) -> Self {
        Self {
            re: vec![0.0; len],
            im: vec![0.0; len],
        }
    }

    fn clear(&mut self) {
        self.re.fill(0.0);
        self.im.fill(0.0);
    }
}

/// Precomputed radix-2 FFT plan with bit-reversal swap pairs and stage-contiguous
/// forward/inverse twiddle tables (eliminates per-block `sin`/`cos` and drift).
struct FftPlan {
    n: usize,
    bitrev: Vec<(usize, usize)>,
    /// Stage-contiguous twiddles for `len = 2, 4, ..., n`.
    /// Stage with `half = len / 2` occupies `[half - 1 .. 2 * half - 1]`.
    fwd_re: Vec<f32>,
    fwd_im: Vec<f32>,
    inv_re: Vec<f32>,
    inv_im: Vec<f32>,
    inv_scale: f32,
}

impl FftPlan {
    fn new(n: usize) -> Self {
        debug_assert!(n.is_power_of_two() && n > 1);
        let mut bitrev = Vec::new();
        let mut j = 0usize;
        for i in 1..n {
            let mut bit = n >> 1;
            while j & bit != 0 {
                j ^= bit;
                bit >>= 1;
            }
            j ^= bit;
            if i < j {
                bitrev.push((i, j));
            }
        }
        let total = n - 1;
        let mut fwd_re = Vec::with_capacity(total);
        let mut fwd_im = Vec::with_capacity(total);
        let mut inv_re = Vec::with_capacity(total);
        let mut inv_im = Vec::with_capacity(total);
        let mut len = 2usize;
        while len <= n {
            let half = len / 2;
            let base = TAU / len as f32;
            for k in 0..half {
                let angle = base * k as f32;
                let (s, c) = angle.sin_cos();
                fwd_re.push(c);
                fwd_im.push(-s);
                inv_re.push(c);
                inv_im.push(s);
            }
            len *= 2;
        }
        Self {
            n,
            bitrev,
            fwd_re,
            fwd_im,
            inv_re,
            inv_im,
            inv_scale: 1.0 / n as f32,
        }
    }

    fn run(&self, buf: &mut Spectrum, inverse: bool) {
        debug_assert_eq!(buf.re.len(), self.n);
        debug_assert_eq!(buf.im.len(), self.n);
        let (tw_re, tw_im) = if inverse {
            (&self.inv_re, &self.inv_im)
        } else {
            (&self.fwd_re, &self.fwd_im)
        };
        #[cfg(any(target_arch = "x86", target_arch = "x86_64"))]
        if std::is_x86_feature_detected!("avx2") && std::is_x86_feature_detected!("fma") {
            // SAFETY: runtime-verified AVX2 + FMA; slice lengths match `self.n`.
            unsafe {
                self.run_avx2_fma(&mut buf.re, &mut buf.im, tw_re, tw_im, inverse);
            }
            return;
        }
        self.run_scalar(&mut buf.re, &mut buf.im, tw_re, tw_im, inverse);
    }

    fn run_scalar(&self, re: &mut [f32], im: &mut [f32], tw_re: &[f32], tw_im: &[f32], inverse: bool) {
        for &(i, j) in &self.bitrev {
            re.swap(i, j);
            im.swap(i, j);
        }
        // Stage 1: len = 2, half = 1, twiddle = (1, 0)
        for start in (0..self.n).step_by(2) {
            let (er, ei) = (re[start], im[start]);
            let (or, oi) = (re[start + 1], im[start + 1]);
            re[start] = er + or;
            im[start] = ei + oi;
            re[start + 1] = er - or;
            im[start + 1] = ei - oi;
        }
        let mut len = 4usize;
        while len <= self.n {
            let half = len / 2;
            let off = half - 1;
            let wr = &tw_re[off..off + half];
            let wi = &tw_im[off..off + half];
            for start in (0..self.n).step_by(len) {
                for k in 0..half {
                    let u = start + k;
                    let v = u + half;
                    let (er, ei) = (re[u], im[u]);
                    let (or, oi) = (re[v], im[v]);
                    let tr = or * wr[k] - oi * wi[k];
                    let ti = or * wi[k] + oi * wr[k];
                    re[u] = er + tr;
                    im[u] = ei + ti;
                    re[v] = er - tr;
                    im[v] = ei - ti;
                }
            }
            len *= 2;
        }
        if inverse {
            let s = self.inv_scale;
            for (r, i) in re.iter_mut().zip(im.iter_mut()) {
                *r *= s;
                *i *= s;
            }
        }
    }

    #[cfg(any(target_arch = "x86", target_arch = "x86_64"))]
    #[target_feature(enable = "avx2,fma")]
    unsafe fn run_avx2_fma(&self, re: &mut [f32], im: &mut [f32], tw_re: &[f32], tw_im: &[f32], inverse: bool) {
        #[cfg(target_arch = "x86")]
        use std::arch::x86::*;
        #[cfg(target_arch = "x86_64")]
        use std::arch::x86_64::*;

        for &(i, j) in &self.bitrev {
            re.swap(i, j);
            im.swap(i, j);
        }
        // Small stages (half = 1, 2, 4): scalar with specialized half=1/2.
        for start in (0..self.n).step_by(2) {
            let (er, ei) = (re[start], im[start]);
            let (or, oi) = (re[start + 1], im[start + 1]);
            re[start] = er + or;
            im[start] = ei + oi;
            re[start + 1] = er - or;
            im[start + 1] = ei - oi;
        }
        let mut len = 4usize;
        while len <= self.n && len < 16 {
            let half = len / 2;
            let off = half - 1;
            let wr = &tw_re[off..off + half];
            let wi = &tw_im[off..off + half];
            for start in (0..self.n).step_by(len) {
                for k in 0..half {
                    let u = start + k;
                    let v = u + half;
                    let (er, ei) = (re[u], im[u]);
                    let (or, oi) = (re[v], im[v]);
                    let tr = or.mul_add(wr[k], -(oi * wi[k]));
                    let ti = or.mul_add(wi[k], oi * wr[k]);
                    re[u] = er + tr;
                    im[u] = ei + ti;
                    re[v] = er - tr;
                    im[v] = ei - ti;
                }
            }
            len *= 2;
        }
        // Vectorized 8-wide stages (half >= 8, always divisible by 8).
        let re_ptr = re.as_mut_ptr();
        let im_ptr = im.as_mut_ptr();
        while len <= self.n {
            let half = len / 2;
            let off = half - 1;
            // SAFETY: `off + half == 2 * half - 1 <= n - 1 == tw_re.len()`.
            let wr_ptr = unsafe { tw_re.as_ptr().add(off) };
            let wi_ptr = unsafe { tw_im.as_ptr().add(off) };
            for start in (0..self.n).step_by(len) {
                let mut k = 0usize;
                while k < half {
                    let u = start + k;
                    let v = u + half;
                    // SAFETY: `v + 8 <= start + len <= n` and `k + 8 <= half`.
                    unsafe {
                        let er = _mm256_loadu_ps(re_ptr.add(u));
                        let ei = _mm256_loadu_ps(im_ptr.add(u));
                        let or = _mm256_loadu_ps(re_ptr.add(v));
                        let oi = _mm256_loadu_ps(im_ptr.add(v));
                        let wr = _mm256_loadu_ps(wr_ptr.add(k));
                        let wi = _mm256_loadu_ps(wi_ptr.add(k));
                        let tr = _mm256_fmsub_ps(or, wr, _mm256_mul_ps(oi, wi));
                        let ti = _mm256_fmadd_ps(or, wi, _mm256_mul_ps(oi, wr));
                        _mm256_storeu_ps(re_ptr.add(u), _mm256_add_ps(er, tr));
                        _mm256_storeu_ps(im_ptr.add(u), _mm256_add_ps(ei, ti));
                        _mm256_storeu_ps(re_ptr.add(v), _mm256_sub_ps(er, tr));
                        _mm256_storeu_ps(im_ptr.add(v), _mm256_sub_ps(ei, ti));
                    }
                    k += 8;
                }
            }
            len *= 2;
        }
        if inverse {
            let s = _mm256_set1_ps(self.inv_scale);
            let mut i = 0usize;
            while i + 8 <= self.n {
                // SAFETY: `i + 8 <= self.n`.
                unsafe {
                    let r = _mm256_mul_ps(_mm256_loadu_ps(re_ptr.add(i)), s);
                    let m = _mm256_mul_ps(_mm256_loadu_ps(im_ptr.add(i)), s);
                    _mm256_storeu_ps(re_ptr.add(i), r);
                    _mm256_storeu_ps(im_ptr.add(i), m);
                }
                i += 8;
            }
            while i < self.n {
                re[i] *= self.inv_scale;
                im[i] *= self.inv_scale;
                i += 1;
            }
        }
    }
}

/// Complex multiply-accumulate `sum += x * h` across equal-length SoA slices.
fn complex_mac(sum: &mut Spectrum, x: &Spectrum, h: &Spectrum) {
    let n = sum.re.len();
    debug_assert_eq!(sum.im.len(), n);
    debug_assert_eq!(x.re.len(), n);
    debug_assert_eq!(x.im.len(), n);
    debug_assert_eq!(h.re.len(), n);
    debug_assert_eq!(h.im.len(), n);
    #[cfg(any(target_arch = "x86", target_arch = "x86_64"))]
    if std::is_x86_feature_detected!("avx2") && std::is_x86_feature_detected!("fma") {
        // SAFETY: runtime-verified AVX2 + FMA; all slices have identical length `n`.
        unsafe {
            complex_mac_avx2_fma(&mut sum.re, &mut sum.im, &x.re, &x.im, &h.re, &h.im);
        }
        return;
    }
    complex_mac_scalar(&mut sum.re, &mut sum.im, &x.re, &x.im, &h.re, &h.im);
}

fn complex_mac_scalar(sr: &mut [f32], si: &mut [f32], xr: &[f32], xi: &[f32], hr: &[f32], hi: &[f32]) {
    for i in 0..sr.len() {
        sr[i] += xr[i] * hr[i] - xi[i] * hi[i];
        si[i] += xr[i] * hi[i] + xi[i] * hr[i];
    }
}

#[cfg(any(target_arch = "x86", target_arch = "x86_64"))]
#[target_feature(enable = "avx2,fma")]
unsafe fn complex_mac_avx2_fma(sr: &mut [f32], si: &mut [f32], xr: &[f32], xi: &[f32], hr: &[f32], hi: &[f32]) {
    #[cfg(target_arch = "x86")]
    use std::arch::x86::*;
    #[cfg(target_arch = "x86_64")]
    use std::arch::x86_64::*;

    let n = sr.len();
    let sr_p = sr.as_mut_ptr();
    let si_p = si.as_mut_ptr();
    let xr_p = xr.as_ptr();
    let xi_p = xi.as_ptr();
    let hr_p = hr.as_ptr();
    let hi_p = hi.as_ptr();
    let mut i = 0usize;
    while i + 8 <= n {
        // SAFETY: `i + 8 <= n` across all six equal-length slices.
        unsafe {
            let xrv = _mm256_loadu_ps(xr_p.add(i));
            let xiv = _mm256_loadu_ps(xi_p.add(i));
            let hrv = _mm256_loadu_ps(hr_p.add(i));
            let hiv = _mm256_loadu_ps(hi_p.add(i));
            let mut srv = _mm256_loadu_ps(sr_p.add(i));
            let mut siv = _mm256_loadu_ps(si_p.add(i));
            srv = _mm256_fmadd_ps(xrv, hrv, srv);
            srv = _mm256_fnmadd_ps(xiv, hiv, srv);
            siv = _mm256_fmadd_ps(xrv, hiv, siv);
            siv = _mm256_fmadd_ps(xiv, hrv, siv);
            _mm256_storeu_ps(sr_p.add(i), srv);
            _mm256_storeu_ps(si_p.add(i), siv);
        }
        i += 8;
    }
    while i < n {
        sr[i] += xr[i] * hr[i] - xi[i] * hi[i];
        si[i] += xr[i] * hi[i] + xi[i] * hr[i];
        i += 1;
    }
}

/// One stream's convolution state.
pub(crate) struct Convolver {
    block: usize,
    channels: usize,
    fft: FftPlan,
    /// [channel][filter block]
    filters: Vec<Vec<Spectrum>>,
    /// Ring buffer of past input spectra per channel: [channel][ring slot].
    history: Vec<Vec<Spectrum>>,
    /// Index of the newest slot in `history[channel]`.
    head: Vec<usize>,
    /// Reusable accumulation scratch buffer (avoids per-block heap allocation).
    sum: Spectrum,
    /// Samples carried from one output block to the next.
    tail: Vec<Vec<f32>>,
}

impl Convolver {
    /// `ir` holds `ir_floats` floats per channel. With `stereo_ir` each
    /// channel has its own filter; otherwise one filter feeds both.
    pub(crate) fn new(
        ir: &[f32],
        ir_floats: usize,
        block: usize,
        channels: usize,
        stereo_ir: bool,
    ) -> Option<Self> {
        if !block.is_power_of_two() || block == 0 || !(1..=2).contains(&channels) {
            return None;
        }
        let fft_len = block * 2;
        let pairs = ir_floats / 2;
        let mut blocks = pairs / block;
        if blocks == 0 || ir.len() < ir_floats * if stereo_ir { channels } else { 1 } {
            return None;
        }
        // The title's IRs end in one partition that is not a filter: it
        // starts with the word 0xfffface1 (not a number as a float), seen in
        // every IR of build 1.0.2.1, 2,048 floats before `ir_floats` ends.
        // The filter is the partitions before the first such one.
        let ends = |at: usize| ir.get(at).is_some_and(|v| v.to_bits() == 0xffff_ace1 || !v.is_finite());
        if let Some(first) = (0..blocks).find(|&filter| ends(filter * block * 2)) {
            blocks = first;
            if blocks == 0 {
                return None;
            }
        }
        let fft = FftPlan::new(fft_len);
        let mut filters = Vec::with_capacity(channels);
        for channel in 0..channels {
            let source = if stereo_ir { channel } else { 0 };
            let base = source * ir_floats;
            let mut per_block = Vec::with_capacity(blocks);
            for filter in 0..blocks {
                let at = base + filter * block * 2;
                let stored = &ir[at..at + block * 2];
                let mut spectrum = Spectrum::zeros(fft_len);
                for (bin, pair) in stored.as_chunks::<2>().0.iter().enumerate() {
                    // A stray word that is not a number would make every
                    // output sample infinite: it counts as zero.
                    let clean = |v: f32| if v.is_finite() { v } else { 0.0 };
                    spectrum.re[bin] = clean(pair[0]);
                    spectrum.im[bin] = clean(pair[1]);
                }
                // Bin `block` (Nyquist) was not stored; the upper half is
                // the conjugate mirror of the lower half.
                for bin in 1..block {
                    spectrum.re[fft_len - bin] = spectrum.re[bin];
                    spectrum.im[fft_len - bin] = -spectrum.im[bin];
                }
                // The title's partitions are windows of 2 * `block` samples
                // a `block` apart (each one's second half is the next one's
                // first: measured on build 1.0.2.1's IRs). The overlap-add
                // below wants `block` samples zero-padded: keep the first
                // half of each window, the next partition holds the rest.
                fft.run(&mut spectrum, true);
                spectrum.re[block..].fill(0.0);
                spectrum.im.fill(0.0);
                fft.run(&mut spectrum, false);
                per_block.push(spectrum);
            }
            filters.push(per_block);
        }
        let history = (0..channels)
            .map(|_| vec![Spectrum::zeros(fft_len); blocks])
            .collect();
        let head = vec![0; channels];
        let sum = Spectrum::zeros(fft_len);
        let tail = vec![vec![0.0; block]; channels];
        Some(Self {
            block,
            channels,
            fft,
            filters,
            history,
            head,
            sum,
            tail,
        })
    }

    /// Clears the block history, for the tests.
    #[cfg(test)]
    pub(crate) fn reset(&mut self) {
        for channel in &mut self.history {
            for spectrum in channel {
                spectrum.clear();
            }
        }
        self.head.fill(0);
        for tail in &mut self.tail {
            tail.fill(0.0);
        }
    }

    /// Convolves one block. `input` and `output` are interleaved unless the
    /// matching deinterleaved flag is set; `gains` is `[begin, end]`, ramped
    /// linearly over the block as the console command specifies.
    pub(crate) fn process(
        &mut self,
        input: &[f32],
        output: &mut [f32],
        gains: [f32; 2],
        deinterleaved_input: bool,
        deinterleaved_output: bool,
    ) -> bool {
        let needed = self.block * self.channels;
        if input.len() < needed || output.len() < needed {
            return false;
        }
        let blocks = self.filters[0].len();
        for channel in 0..self.channels {
            // Advance ring head backwards so slot `head` holds the newest input
            // and `(head + k) % blocks` holds the k-th past block.
            let next_head = if self.head[channel] == 0 { blocks - 1 } else { self.head[channel] - 1 };
            self.head[channel] = next_head;

            let slot = &mut self.history[channel][next_head];
            if deinterleaved_input {
                let src = &input[channel * self.block..(channel + 1) * self.block];
                slot.re[..self.block].copy_from_slice(src);
            } else {
                for frame in 0..self.block {
                    slot.re[frame] = input[frame * self.channels + channel];
                }
            }
            slot.re[self.block..].fill(0.0);
            slot.im.fill(0.0);
            self.fft.run(slot, false);

            self.sum.clear();
            let history = &self.history[channel];
            let filters = &self.filters[channel];
            // Walk the ring in two contiguous slices (no modulo per step).
            let (tail_hist, wrap_hist) = history.split_at(next_head);
            for (past, filter) in wrap_hist.iter().chain(tail_hist.iter()).zip(filters) {
                complex_mac(&mut self.sum, past, filter);
            }
            self.fft.run(&mut self.sum, true);

            let step = (gains[1] - gains[0]) / self.block as f32;
            let tail = &mut self.tail[channel];
            let wet_re = &self.sum.re;
            if deinterleaved_output {
                let dst = &mut output[channel * self.block..(channel + 1) * self.block];
                for frame in 0..self.block {
                    let wet = wet_re[frame] + tail[frame];
                    let gain = gains[0] + step * frame as f32;
                    dst[frame] = wet * gain;
                }
            } else {
                for frame in 0..self.block {
                    let wet = wet_re[frame] + tail[frame];
                    let gain = gains[0] + step * frame as f32;
                    output[frame * self.channels + channel] = wet * gain;
                }
            }
            tail.copy_from_slice(&wet_re[self.block..self.block * 2]);
        }
        true
    }
}

/// Builds the console's frequency-domain IR from a time-domain filter, for
/// the tests. `block` complex pairs are stored per filter block.
#[cfg(test)]
pub(crate) fn encode_ir(time: &[f32], block: usize) -> Vec<f32> {
    let blocks = time.len() / block;
    let fft = FftPlan::new(block * 2);
    let mut out = Vec::with_capacity(blocks * block * 2);
    let mut spectrum = Spectrum::zeros(block * 2);
    for block_index in 0..blocks {
        let slice = &time[block_index * block..(block_index + 1) * block];
        spectrum.re[..block].copy_from_slice(slice);
        spectrum.re[block..].fill(0.0);
        spectrum.im.fill(0.0);
        fft.run(&mut spectrum, false);
        for bin in 0..block {
            out.push(spectrum.re[bin]);
            out.push(spectrum.im[bin]);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Direct time-domain convolution, the reference for the FFT path.
    fn direct(input: &[f32], ir: &[f32]) -> Vec<f32> {
        let mut out = vec![0.0; input.len()];
        for (i, &x) in input.iter().enumerate() {
            for (j, &h) in ir.iter().enumerate() {
                if i + j < out.len() {
                    out[i + j] += x * h;
                }
            }
        }
        out
    }

    fn stream(ir: &[f32], input: &[f32], block: usize, channels: usize) -> Vec<f32> {
        let encoded = encode_ir(ir, block);
        let mut convolver =
            Convolver::new(&encoded, encoded.len(), block, channels, false).unwrap();
        let mut output = vec![0.0f32; input.len()];
        for (block_index, chunk) in input.as_chunks::<512>().0.iter().enumerate() {
            assert!(convolver.process(
                &chunk[..block],
                &mut output[block_index * block..(block_index + 1) * block],
                [1.0, 1.0],
                false,
                false,
            ));
        }
        output
    }

    #[test]
    fn fft_round_trips_a_real_signal() {
        for n in [16usize, 1024, 2048] {
            let plan = FftPlan::new(n);
            let mut values = Spectrum::zeros(n);
            for i in 0..n {
                values.re[i] = (i as f32 * 0.3).sin();
            }
            let original = values.clone();
            plan.run(&mut values, false);
            plan.run(&mut values, true);
            for i in 0..n {
                assert!(
                    (values.re[i] - original.re[i]).abs() < 1e-4
                        && (values.im[i] - original.im[i]).abs() < 1e-4,
                    "mismatch at n={n} i={i}"
                );
            }
        }
    }

    #[cfg(any(target_arch = "x86", target_arch = "x86_64"))]
    #[test]
    fn avx2_fft_and_mac_match_scalar() {
        if !(std::is_x86_feature_detected!("avx2") && std::is_x86_feature_detected!("fma")) {
            return;
        }
        let n = 1024;
        let plan = FftPlan::new(n);
        let mut a = Spectrum::zeros(n);
        let mut b = Spectrum::zeros(n);
        for i in 0..n {
            a.re[i] = ((i * 37) % 101) as f32 / 101.0 - 0.5;
            a.im[i] = ((i * 53) % 97) as f32 / 97.0 - 0.5;
            b.re[i] = ((i * 71) % 89) as f32 / 89.0 - 0.5;
            b.im[i] = ((i * 29) % 83) as f32 / 83.0 - 0.5;
        }
        let mut a_scalar = a.clone();
        let mut a_simd = a.clone();
        plan.run_scalar(&mut a_scalar.re, &mut a_scalar.im, &plan.fwd_re, &plan.fwd_im, false);
        unsafe { plan.run_avx2_fma(&mut a_simd.re, &mut a_simd.im, &plan.fwd_re, &plan.fwd_im, false) };
        for i in 0..n {
            assert!((a_scalar.re[i] - a_simd.re[i]).abs() < 1e-4);
            assert!((a_scalar.im[i] - a_simd.im[i]).abs() < 1e-4);
        }
        let mut s_scalar = Spectrum::zeros(n);
        let mut s_simd = Spectrum::zeros(n);
        complex_mac_scalar(&mut s_scalar.re, &mut s_scalar.im, &a.re, &a.im, &b.re, &b.im);
        unsafe { complex_mac_avx2_fma(&mut s_simd.re, &mut s_simd.im, &a.re, &a.im, &b.re, &b.im) };
        for i in 0..n {
            assert!((s_scalar.re[i] - s_simd.re[i]).abs() < 1e-5);
            assert!((s_scalar.im[i] - s_simd.im[i]).abs() < 1e-5);
        }
    }

    #[test]
    fn impulse_response_copies_the_input() {
        let mut input = vec![0.0f32; 1024];
        input[3] = 1.0;
        let mut ir = vec![0.0f32; 512];
        ir[0] = 1.0;
        let got = stream(&ir, &input, 512, 1);
        let expected = direct(&input, &ir);
        for (a, b) in got.iter().zip(&expected) {
            assert!((a - b).abs() < 1e-3, "{a} != {b}");
        }
    }

    #[test]
    fn matches_direct_convolution_over_several_blocks() {
        const BLOCK: usize = 512;
        let input: Vec<f32> = (0..BLOCK * 4)
            .map(|i| (i as f32 * 0.07).sin() * 0.6)
            .collect();
        let ir: Vec<f32> = (0..BLOCK * 2)
            .map(|i| (-(i as f32) / 300.0).exp() * (i as f32 * 0.11).sin() * 0.2)
            .collect();
        let got = stream(&ir, &input, BLOCK, 1);
        let expected = direct(&input, &ir);
        let error: f32 = got
            .iter()
            .zip(&expected)
            .map(|(a, b)| (a - b).abs())
            .fold(0.0, f32::max);
        assert!(error < 0.02, "largest error {error}");
    }

    #[test]
    fn stereo_streams_keep_their_channels() {
        const BLOCK: usize = 512;
        let mut ir_left = vec![0.0f32; BLOCK];
        ir_left[0] = 1.0;
        let mut ir_right = vec![0.0f32; BLOCK];
        ir_right[4] = 0.5;
        let mut encoded = encode_ir(&ir_left, BLOCK);
        encoded.extend(encode_ir(&ir_right, BLOCK));
        // `impulseResponseLengthInFloats` is per channel for a stereo IR.
        let per_channel = encoded.len() / 2;
        let mut convolver = Convolver::new(&encoded, per_channel, BLOCK, 2, true).unwrap();
        let mut input = vec![0.0f32; BLOCK * 2];
        input[0] = 1.0; // left frame 0
        input[1] = 1.0; // right frame 0
        let mut output = vec![0.0f32; BLOCK * 2];
        assert!(convolver.process(&input, &mut output, [1.0, 1.0], false, false));
        assert!((output[0] - 1.0).abs() < 1e-3, "left passed through");
        assert!(output[1].abs() < 1e-3, "right delayed by four frames");
        assert!((output[4 * 2 + 1] - 0.5).abs() < 1e-3, "right echo");
    }

    #[test]
    fn ramped_gains_and_reset_change_the_output() {
        const BLOCK: usize = 512;
        let mut ir = vec![0.0f32; BLOCK];
        ir[0] = 1.0;
        let encoded = encode_ir(&ir, BLOCK);
        let mut convolver = Convolver::new(&encoded, encoded.len(), BLOCK, 1, false).unwrap();
        let input = vec![1.0f32; BLOCK];
        let mut output = vec![0.0f32; BLOCK];
        assert!(convolver.process(&input, &mut output, [0.0, 1.0], false, false));
        assert!(output[0].abs() < 1e-3);
        // The console does not store the Nyquist bin, so a reconstructed
        // impulse is off by a fraction of a percent.
        assert!(
            (output[BLOCK - 1] - 1.0).abs() < 5e-3,
            "gain ramps to one, got {}",
            output[BLOCK - 1]
        );
        convolver.reset();
        output.fill(0.0);
        assert!(convolver.process(&input, &mut output, [1.0, 1.0], false, false));
        assert!((output[0] - 1.0).abs() < 1e-3, "reset clears the history");
    }

    #[test]
    fn rejects_bad_layouts_and_buffers() {
        const BLOCK: usize = 512;
        let encoded = encode_ir(&vec![0.0f32; BLOCK], BLOCK);
        assert!(Convolver::new(&encoded, encoded.len(), 0, 1, false).is_none());
        assert!(Convolver::new(&encoded, encoded.len(), BLOCK, 3, false).is_none());
        assert!(Convolver::new(&encoded, 4, BLOCK, 1, false).is_none());
        let mut convolver = Convolver::new(&encoded, encoded.len(), BLOCK, 1, false).unwrap();
        let short = Vec::new();
        let mut output = Vec::new();
        assert!(!convolver.process(&short, &mut output, [1.0, 1.0], false, false));
    }

    /// The IR as build 1.0.2.1 of the title hands it over: partition `k`
    /// is the spectrum of `time[k * block..k * block + 2 * block]` (2-block
    /// windows a block apart), and one last partition starts with the word
    /// 0xfffface1.
    fn title_ir(time: &[f32], block: usize) -> Vec<f32> {
        let blocks = time.len() / block;
        let fft = FftPlan::new(block * 2);
        let mut out = Vec::with_capacity((blocks + 1) * block * 2);
        let mut spectrum = Spectrum::zeros(block * 2);
        for block_index in 0..blocks {
            for i in 0..block * 2 {
                spectrum.re[i] = time.get(block_index * block + i).copied().unwrap_or(0.0);
            }
            spectrum.im.fill(0.0);
            fft.run(&mut spectrum, false);
            for bin in 0..block {
                out.push(spectrum.re[bin]);
                out.push(spectrum.im[bin]);
            }
        }
        let mut trailer = vec![0.0f32; block * 2];
        trailer[0] = f32::from_bits(0xffff_ace1);
        out.extend(trailer);
        out
    }

    #[test]
    fn the_title_s_ir_layout_convolves_exactly() {
        const BLOCK: usize = 512;
        let ir: Vec<f32> = (0..BLOCK * 3).map(|i| ((i * 7919) % 97) as f32 / 97.0 - 0.5).collect();
        let input: Vec<f32> = (0..BLOCK * 6).map(|i| ((i * 104_729) % 89) as f32 / 89.0 - 0.5).collect();
        let encoded = title_ir(&ir, BLOCK);
        let mut convolver = Convolver::new(&encoded, encoded.len(), BLOCK, 1, false).unwrap();
        let mut output = vec![0.0f32; input.len()];
        for (block_index, chunk) in input.chunks(BLOCK).enumerate() {
            assert!(convolver.process(
                chunk,
                &mut output[block_index * BLOCK..(block_index + 1) * BLOCK],
                [1.0, 1.0],
                false,
                false,
            ));
        }
        let reference = direct(&input, &ir);
        assert!(output.iter().all(|s| s.is_finite()), "the trailer partition reached the output");
        // As matches_direct_convolution_over_several_blocks: f32 FFTs. Windows
        // used whole would double their overlaps, an error the size of the
        // signal itself.
        let error = output.iter().zip(&reference).map(|(a, b)| (a - b).abs()).fold(0.0, f32::max);
        assert!(error < 0.02, "largest error {error}");
    }
}
