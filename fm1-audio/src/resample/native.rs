//! Word-aligned stereo FIR kernels in kernels.S. The result at each phase
//! is a pair of unscaled i32 sums in left, right order.

const _: () = {
    assert!(cfg!(target_endian = "little") && usize::BITS == 32);
    assert!(align_of::<u32>() == 4 && align_of::<i32>() == 4);
};

// SAFETY: These C ABI leaf functions save and restore r4 through r9 and
// the stack, retain no pointers, and neither call out nor access peripherals.
// Each group covers exactly 16 taps, including the eight iterations
// over two taps each in the word kernels. All return after the last store.
unsafe extern "C" {
    /// # Safety
    /// For the duration of the call provide 16 * groups initialized, readable,
    /// four-byte-aligned stereo frames and as many readable weight words,
    /// starting at the first of each. Provide exclusive, disjoint output for
    /// both stereo sums. Groups must be 4 or 8.
    fn fm1_audio_fir_v1_pair(
        samples: *const [i16; 2],
        weights: *const u32,
        out: *mut [[i32; 2]; 2],
        groups: usize,
    );

    /// # Safety
    /// As for the forward pair, except weights must point at the *last*
    /// word of the readable span. Only the weight address decrements.
    fn fm1_audio_fir_v1_reverse(
        samples: *const [i16; 2],
        weights: *const u32,
        out: *mut [[i32; 2]; 2],
        groups: usize,
    );

    /// # Safety
    /// For the duration of the call provide 64 readable stereo frames
    /// and 64 initialized i16 coefficients, both starting on four-byte
    /// boundaries. Provide an exclusive, disjoint stereo output. Pass
    /// four groups, each reading 16 frames and eight coefficient words.
    fn fm1_audio_fir_v1_words(
        samples: *const [i16; 2],
        weights: *const i16,
        out: *mut [i32; 2],
        groups: usize,
    );

    /// # Safety
    /// As for words, except samples points at the last of the 64 stereo
    /// frames. The kernel reads the frames backwards and weights forwards.
    fn fm1_audio_fir_v1_words_reverse(
        samples: *const [i16; 2],
        weights: *const i16,
        out: *mut [i32; 2],
        groups: usize,
    );
}

#[inline(always)]
pub(super) fn words(samples: &[[i16; 2]], weights: &[i16; 64], reverse: bool) -> [i32; 2] {
    assert_eq!(samples.len(), 64);
    assert!(samples.as_ptr().cast::<u32>().is_aligned());
    assert!(weights.as_ptr().cast::<u32>().is_aligned());
    let mut out = [0; 2];
    if reverse {
        let last = samples.as_ptr_range().end.wrapping_sub(1);
        // SAFETY: The pointer keeps the slice's provenance. With four-byte
        // stride and aligned base, frames 63 through 0 are all aligned.
        // Four groups read exactly those frames and 32 aligned words from
        // the contiguous i16 array. Both borrows last through the single
        // stereo store into the exclusive, disjoint local.
        unsafe { fm1_audio_fir_v1_words_reverse(last, weights.as_ptr(), &mut out, 4) };
    } else {
        // SAFETY: The checks and array type give four-byte-aligned, live
        // inputs covering four groups of 16 frames and eight coefficient
        // words each. The fresh local exclusively receives the stereo sum.
        unsafe { fm1_audio_fir_v1_words(samples.as_ptr(), weights.as_ptr(), &mut out, 4) };
    }
    out
}

pub(super) fn pair(samples: &[[i16; 2]], weights: &[u32], reverse: bool) -> [[i32; 2]; 2] {
    let n = weights.len();
    assert!(matches!(n, 64 | 128) && samples.len() == n);
    assert!(samples.as_ptr().cast::<u32>().is_aligned());
    let groups = n / 16;
    let mut out = [[0; 2]; 2];
    if reverse {
        let last = weights.as_ptr_range().end.wrapping_sub(1);
        // SAFETY: The pointer keeps the entire slice's provenance. Starting
        // at its last word, n post-decrement loads end with index zero.
        // The checked frame slice covers n aligned forward loads. Both
        // inputs stay borrowed through the two stores to the fresh output.
        unsafe { fm1_audio_fir_v1_reverse(samples.as_ptr(), last, &mut out, groups) };
    } else {
        // SAFETY: The equal slices supply exactly 16 * groups initialized
        // words each, aligned by the check and u32 type. The two stereo
        // stores fully fit the disjoint, exclusively borrowed local.
        unsafe { fm1_audio_fir_v1_pair(samples.as_ptr(), weights.as_ptr(), &mut out, groups) };
    }
    out
}
