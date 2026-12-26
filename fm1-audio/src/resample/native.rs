//! Word-aligned stereo FIR kernels in kernels.S. The result at each phase
//! is a pair of unscaled i32 sums in left, right order.

const _: () = {
    assert!(cfg!(target_endian = "little") && usize::BITS == 32);
    assert!(align_of::<u32>() == 4 && align_of::<i32>() == 4);
};

// SAFETY: These C ABI leaf functions save and restore r4 through r9 and
// the stack, retain no pointers, and neither call out nor access peripherals.
// A positive group count executes exactly that many 16-tap repeats.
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
    /// For this call provide 64 initialized, readable, word-aligned frames
    /// and 64 readable i16 weights in forward order. Provide an exclusive
    /// disjoint stereo output and pass exactly four groups.
    fn fm1_audio_fir_v1_single(
        samples: *const [i16; 2],
        weights: *const i16,
        out: *mut [i32; 2],
        groups: usize,
    );
}

pub(super) fn single(samples: &[[i16; 2]], weights: &[i16; 64]) -> [i32; 2] {
    assert_eq!(samples.len(), 64);
    assert!(samples.as_ptr().cast::<u32>().is_aligned());
    let mut out = [0; 2];
    // SAFETY: Both borrows cover the four groups of 16 reads, with word
    // alignment checked above and halfword alignment from the weight type.
    // The fresh local is exclusive and covers the one stereo store.
    unsafe { fm1_audio_fir_v1_single(samples.as_ptr(), weights.as_ptr(), &mut out, 4) };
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
