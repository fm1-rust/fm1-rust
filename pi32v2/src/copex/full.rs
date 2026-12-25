//! Approximate functions for every argument, including infinities and NaN.
//!
//! On pi32v2, these call the `__copex_*` functions in the compiler-rt that comes
//! with pi32v2 LLVM 23.1.8-5 or later. They take roughly twice the time of the
//! inline functions in the crate root. They check for special values and keep the
//! relative error of small results near 1e-6. On other architectures, they call
//! `libm`.
//!
//! Firmware that uses this module must link `libclang_rt.builtins.a`. The `fm1`
//! crate already does.

macro_rules! runtime {
    ($($(#[$doc:meta])* $name:ident($($arg:ident),+) = $copex:ident, $libm:ident;)+) => {
        #[cfg(target_arch = "pi32v2")]
        // SAFETY: pi32v2 compiler-rt exports these non-unwinding C functions
        // with one or two f32 arguments and an f32 result. All inputs are
        // accepted by value. The parent module requires a CPU with COPEX.
        unsafe extern "C" {
            $(safe fn $copex($($arg: f32),+) -> f32;)+
        }

        $(
            $(#[$doc])*
            #[inline]
            #[must_use]
            pub fn $name($($arg: f32),+) -> f32 {
                #[cfg(target_arch = "pi32v2")]
                return $copex($($arg),+);
                #[cfg(not(target_arch = "pi32v2"))]
                libm::$libm($($arg),+)
            }
        )+
    };
}

runtime! {
    /// sin(x). Near a zero other than x = 0, the error is about 2e-7 absolute.
    /// It grows with |x|, as in [`crate::copex::sin`].
    sin(x) = __copex_sinf, sinf;
    /// cos(x), with the error of [`sin`] near every zero.
    cos(x) = __copex_cosf, cosf;
    /// tan(x), with the error growing near the poles and with |x|.
    tan(x) = __copex_tanf, tanf;
    /// eˣ. Results too small for a normal number are 0.
    exp(x) = __copex_expf, expf;
    /// 2ˣ. Results too small for a normal number are 0.
    exp2(x) = __copex_exp2f, exp2f;
    /// 10ˣ. Results too small for a normal number are 0.
    exp10(x) = __copex_exp10f, exp10f;
    /// The natural logarithm. Zero gives -∞ and a negative x gives NaN.
    ln(x) = __copex_logf, logf;
    /// The base-2 logarithm.
    log2(x) = __copex_log2f, log2f;
    /// The base-10 logarithm.
    log10(x) = __copex_log10f, log10f;
    /// xʸ, with the special cases of C's `powf`.
    ///
    /// The error grows with |y ln(x)|, to about 4e-5 near the ends of the
    /// range. It can overflow within that distance of `f32::MAX`.
    powf(x, y) = __copex_powf, powf;
    /// tanh(x).
    tanh(x) = __copex_tanhf, tanhf;
    /// √x. A negative x gives NaN.
    sqrt(x) = __copex_sqrtf, sqrtf;
    /// √(x² + y²), without overflow or underflow on the way.
    hypot(x, y) = __copex_hypotf, hypotf;
    /// The angle of the point (x, y), with the signs and zeros of C's `atan2f`.
    atan2(y, x) = __copex_atan2f, atan2f;
}
