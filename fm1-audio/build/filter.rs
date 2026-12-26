//! Build a bank of fractional-delay low-pass filters on the host. Each row
//! reconstructs one position between input frames. The FM-1 only needs the
//! signed Q14 weights and a stereo dot product.
//!
//! See Julius O. Smith III, Physical Audio Signal Processing,
//! [Windowed Sinc Interpolation](https://www.dsprelated.com/freebooks/pasp/Windowed_Sinc_Interpolation.html)
//! and Spectral Audio Signal Processing,
//! [Kaiser Window](https://www.dsprelated.com/freebooks/sasp/Kaiser_Window.html).

use core::{array, f64::consts::PI};
use std::{
    fs::File,
    io::{self, BufWriter, Write},
    path::Path,
};

const UNITY: i32 = 1 << 14;

// The Kaiser window tapers the sinc at each end of the history. Beta sets
// the tradeoff between transition width and sidelobe level. The constant
// divisor I0(beta) cancels when we normalize each complete row.
fn kaiser(radius: f64) -> f64 {
    // I0(x) = sum_m (x^2 / 4)^m / (m!)^2 (NIST DLMF 10.25.2, order zero).
    // Here x = beta * sqrt(1 - radius^2). Squaring eliminates the root.
    const BETA: f64 = 6.65;
    let quarter_square = BETA * BETA * (1.0 - radius * radius) / 4.0;

    // Consecutive terms have ratio (x^2 / 4) / m^2. At x <= 6.65 the
    // first omitted term (m = 24) is below 3e-23 and the rest decrease
    // by at least a factor of 50 per step.
    let mut term = 1.0;
    let mut sum = term;
    for m in 1..24 {
        let order = f64::from(m);
        term *= quarter_square / (order * order);
        sum += term;
    }
    sum
}

// History runs oldest to newest. A delay of N/2 input frames places
// phase zero at tap N/2 - 1. A positive phase moves toward newer samples.
#[allow(
    clippy::arithmetic_side_effects,
    reason = "At most 128 i16 taps fit in i32 and each floor leaves room for one unit"
)]
fn row<const N: usize>(cutoff: f64, phase: f64) -> [i16; N] {
    let half = f64::from(u16::try_from(N / 2).expect("short FIR"));
    let weights = array::from_fn::<_, N, _>(|k| {
        let t = f64::from(u16::try_from(k).expect("short FIR")) - (half - 1.0) - phase;

        // An ideal low-pass filter with cutoff c in input Nyquist units
        // has impulse response c * sinc(c * t). At t = 0 use its limit.
        let ideal = if t == 0.0 {
            cutoff
        } else {
            (PI * cutoff * t).sin() / (PI * t)
        };
        ideal * kaiser(t / half)
    });

    // Normalize to unity DC gain before quantizing. Rounding down leaves
    // a small integer deficit, including for rows with negative sidelobes.
    let scale = f64::from(UNITY) / weights.iter().sum::<f64>();
    let scaled = weights.map(|w| w * scale);
    let mut taps = scaled.map(|w| {
        let lower = w.floor();
        assert!((f64::from(i16::MIN)..f64::from(i16::MAX)).contains(&lower));
        #[allow(clippy::cast_possible_truncation, reason = "Checked integral Q14 tap")]
        {
            lower as i16
        }
    });

    // Award the missing units to the largest fractions. Stable sorting
    // resolves ties in history order. Each tap changes by at most one.
    let sum = |row: &[i16; N]| row.iter().copied().map(i32::from).sum::<i32>();
    let missing = usize::try_from(UNITY - sum(&taps)).expect("floor rounds down");
    let mut order = array::from_fn::<_, N, _>(|k| (k, scaled[k] - f64::from(taps[k])));
    order.sort_by(|a, b| b.1.total_cmp(&a.1));
    for &(k, _) in &order[..missing] {
        taps[k] += 1;
    }

    // Every partial sum with signed PCM16 input is bounded in magnitude
    // by 32768 * sum(abs(taps)). Limiting the latter to 65535 keeps even
    // the negative full-scale case and the Q23 rounding bias inside i32.
    assert_eq!(sum(&taps), UNITY);
    let magnitude: i32 = taps.iter().map(|&w| i32::from(w).abs()).sum();
    assert!(magnitude <= 65_535);
    taps
}

fn exact(out: &mut impl Write, cutoff: f64) -> io::Result<()> {
    // For either clock the input advances by D/P frames per output.
    // The reduced ratios have odd P, so each nonzero delay p/P pairs
    // with 1-p/P. Replacing tap k with 63-k at the same time negates
    // k-31-p/P. The windowed sinc is even. Check the equality after
    // quantization because the correction to unity can break a tie.
    let zero = row::<64>(cutoff, 0.0);
    for (name, phases, first) in [("BOARD", 125_u16, 0), ("FILE", 147, 1)] {
        let rows: Vec<_> = (0..phases)
            .map(|p| row::<64>(cutoff, f64::from(p) / f64::from(phases)))
            .collect();
        assert_eq!(rows[0], zero);
        for (a, b) in rows[1..].iter().zip(rows[1..].iter().rev()) {
            assert!(a.iter().eq(b.iter().rev()), "{name} phase reflection");
        }

        // Delay zero has no partner. Keep it once in the DAC bank,
        // followed by 62 more DAC rows. The file bank adds 73 rows.
        let kept = &rows[first..=rows.len() / 2];
        writeln!(
            out,
            "const {name}_TAPS: [[i16; 64]; {}] = {kept:?};",
            kept.len()
        )?;

        // The host oracle uses the original rows and forward tap order.
        writeln!(
            out,
            "#[cfg(test)] static {name}_FULL: [[i16; 64]; {phases}] = {rows:?};"
        )?;
    }
    Ok(())
}

#[allow(
    clippy::arithmetic_side_effects,
    reason = "Interval indices are in 0..32"
)]
fn pairs<const N: usize>(out: &mut impl Write, name: &str, cutoff: f64) -> io::Result<()> {
    // Adjacent rows share a history window. A single word provides both
    // coefficients for tap k, with the earlier phase in the low half.
    let rows = array::from_fn::<_, 33, _>(|i| {
        row::<N>(
            cutoff,
            f64::from(u8::try_from(i).expect("phase index")) / 32.0,
        )
    });

    // Reflecting k about (N-1)/2 and phase p about 1/2 negates the
    // sinc argument. The kernel is even, so interval i reflects to
    // 31-i with its endpoints exchanged. Verify this *after* rounding.
    // At phase 0 or 1 the tie-break can round equal weights differently,
    // so give interval 31 a separate slot instead of reflecting slot 0.
    for i in 1..32 {
        assert!(rows[i].iter().eq(rows[32 - i].iter().rev()));
    }
    writeln!(out, "static {name}: [[u32; {N}]; 17] = [")?;
    for i in (0..16).chain([31]) {
        let packed = array::from_fn::<_, N, _>(|k| {
            u32::from(rows[i][k].cast_unsigned())
                | (u32::from(rows[i + 1][k].cast_unsigned()) << 16)
        });
        writeln!(out, "    {packed:?},")?;
    }
    writeln!(out, "];")
}

/// Generate the phase rows shared by every stream at the same input rate.
pub(super) fn generate(out_dir: &Path) -> io::Result<()> {
    println!("cargo::rerun-if-changed=build/filter.rs");
    let mut out = BufWriter::new(File::create(out_dir.join("filters.rs"))?);

    // Put the cutoff midway between the 18.5 kHz passband edge and
    // 22.05 kHz stopband edge, then divide by Fs / 2. Both clocks can
    // use the lower stopband edge. At 48 kHz the two reduced ratios
    // 147/160 and 125/136 give the exact phase counts.
    const EDGES: f64 = 18_500.0 + 22_050.0;
    exact(&mut out, EDGES / 48_000.0)?;

    // For upsampling, scale both edges with the input's Nyquist limit.
    // For double-rate sources, double the tap count to maintain roughly
    // the same time span and transition width in Hz as the 48 kHz bank.
    pairs::<64>(&mut out, "LOW", EDGES / 44_100.0)?;
    // Fixed 48 kHz streams use the exact phase schedule above.
    // A user-controlled playhead can land between any two such phases.
    pairs::<64>(&mut out, "VARIABLE_48", EDGES / 48_000.0)?;
    pairs::<128>(&mut out, "HIGH_88", EDGES / 88_200.0)?;
    pairs::<128>(&mut out, "HIGH_96", EDGES / 96_000.0)?;
    out.flush()
}
