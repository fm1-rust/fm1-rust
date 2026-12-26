//! The instruction's floating-point modes. Hosts compute the same values with `libm`.

pub use imp::{cos_sin_pi, exp, gain_sqrt, hypot_angle, ln};

#[cfg(target_arch = "pi32v2")]
mod imp {
    use core::arch::asm;

    #[inline(always)]
    fn copex<const MODE: u32>(mut x: f32, mut y: f32) -> (f32, f32) {
        // The hardware uses MODE & 31. Modes 15 and 31 depend on prior
        // instructions, which would violate `pure`. Admit only reviewed modes.
        const { assert!(matches!(MODE, 16 | 17 | 22..=24)) };

        // SAFETY: The parent module requires a CPU with COPEX. For the modes
        // checked above, copex.ppi finishes with both outputs determined by
        // the initialized register pair alone. It changes only r0 and r1,
        // preserving flags and accessing neither memory nor the stack.
        // https://github.com/jvitkauskas/pi32v2-isa/blob/252f224d3f35598d65120ec32558a6cc2166785e/isa/pi32v2.toml#L17773
        unsafe {
            asm!(
                "r1_r0 = copex(r1_r0) ({mode})",
                mode = const MODE,
                inout("r0") x,
                inout("r1") y,
                options(pure, nomem, nostack, preserves_flags),
            );
        }
        (x, y)
    }

    // One-operand modes ignore the second word.

    #[inline(always)]
    pub fn cos_sin_pi(x: f32) -> (f32, f32) {
        copex::<16>(x, x)
    }

    #[inline(always)]
    pub fn hypot_angle(x: f32, y: f32) -> (f32, f32) {
        copex::<17>(x, y)
    }

    #[inline(always)]
    pub fn exp(x: f32) -> f32 {
        copex::<22>(x, x).0
    }

    #[inline(always)]
    pub fn ln(x: f32) -> f32 {
        copex::<23>(x, x).0
    }

    #[inline(always)]
    pub fn gain_sqrt(x: f32) -> f32 {
        copex::<24>(x, x).0
    }
}

#[cfg(not(target_arch = "pi32v2"))]
mod imp {
    use core::{f32::consts::FRAC_1_PI, f64::consts::PI};

    #[expect(
        clippy::cast_possible_truncation,
        reason = "f64 keeps the product with PI from adding an error of its own"
    )]
    pub fn cos_sin_pi(x: f32) -> (f32, f32) {
        let x = f64::from(libm::remainderf(x, 2.0)) * PI;
        (libm::cos(x) as f32, libm::sin(x) as f32)
    }

    /// The circular CORDIC gain times the length, and the angle over pi.
    pub fn hypot_angle(x: f32, y: f32) -> (f32, f32) {
        let angle = if x == 0.0 && y == 0.0 {
            0.0
        } else {
            libm::atan2f(y, x) * FRAC_1_PI
        };
        (libm::hypotf(x, y) * 1.646_760_3, angle)
    }

    pub fn exp(x: f32) -> f32 {
        libm::expf(x)
    }

    pub fn ln(x: f32) -> f32 {
        libm::logf(x)
    }

    /// The hyperbolic CORDIC gain times the square root.
    pub fn gain_sqrt(x: f32) -> f32 {
        libm::sqrtf(x) * 0.828_159_4
    }
}
