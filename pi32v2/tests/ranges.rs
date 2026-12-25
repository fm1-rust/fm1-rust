//! The ranges and errors in the documentation, against f64 results. A host
//! checks the scaling, clamps, and special cases around the instruction.
use core::f64::consts::PI;
use pi32v2::copex as fast;

const HALF_TURN: f32 = core::f32::consts::PI;

/// Check `f` at 10,001 evenly spaced points.
fn sweep(
    low: f32,
    high: f32,
    f: impl Fn(f32) -> f32,
    exact: impl Fn(f64) -> f64,
    error: impl Fn(f64) -> f64,
) {
    for i in 0..=10_000_u16 {
        let x = low + (high - low) * f32::from(i) / 10_000.0;
        let (got, want) = (f64::from(f(x)), exact(f64::from(x)));
        assert!(
            (got - want).abs() <= error(want),
            "f({x}) = {got}, not {want}"
        );
    }
}

fn relative(error: f64) -> impl Fn(f64) -> f64 {
    move |want| error * want.abs()
}

fn absolute(error: f64) -> impl Fn(f64) -> f64 {
    move |_| error
}

#[test]
fn circle() {
    sweep(-1.0, 1.0, fast::sin_pi, |x| (PI * x).sin(), absolute(2e-7));
    sweep(-1.0, 1.0, fast::cos_pi, |x| (PI * x).cos(), absolute(2e-7));
    sweep(-HALF_TURN, HALF_TURN, fast::sin, f64::sin, absolute(3e-7));
    sweep(-HALF_TURN, HALF_TURN, fast::cos, f64::cos, absolute(3e-7));
    sweep(-10.0, 10.0, fast::sin, f64::sin, absolute(1e-6));
    sweep(-1.5, 1.5, fast::tan, f64::tan, |t| {
        4e-7 * (1.0 + t.abs()) * (1.0 + t.abs())
    });
    assert_eq!(fast::sin_cos(1.0), (fast::sin(1.0), fast::cos(1.0)));
    assert_eq!(
        fast::sin_cos_pi(0.3),
        (fast::sin_pi(0.3), fast::cos_pi(0.3))
    );
}

#[test]
fn exponentials() {
    sweep(-31.99, 31.99, fast::exp, f64::exp, relative(3e-7));
    sweep(-46.0, 46.0, fast::exp2, f64::exp2, relative(3e-6));
    sweep(-20.0, 20.0, fast::tanh, f64::tanh, absolute(3e-7));
    for y in [-3.0, -0.5, 0.0, 0.7, 2.0, 5.0] {
        sweep(
            0.01,
            30.0,
            |x| fast::powf(x, y),
            |x| x.powf(f64::from(y)),
            // The logarithm's error times y reaches the exponent.
            |want| 4e-7 * (1.0 + want.ln().abs().max(f64::from(y).abs())) * want,
        );
    }
    assert_eq!(fast::exp(1e30), fast::exp(31.99));
    assert_eq!(fast::exp(f32::NEG_INFINITY), fast::exp(-31.99));
    assert!((fast::tanh(1e30) - 1.0).abs() < 3e-7);
    assert!((fast::tanh(-1e30) + 1.0).abs() < 3e-7);
}

#[test]
fn logarithms() {
    for x in (-64_i16..63)
        .map(|e| 1.3 * f32::from(e).exp2())
        .filter(|&x| x < 9e18)
    {
        let error = |want: f64| (3e-7 * want.abs()).max(4e-7);
        let exact = f64::from(x);
        assert!((f64::from(fast::ln(x)) - exact.ln()).abs() <= error(exact.ln()));
        assert!((f64::from(fast::log2(x)) - exact.log2()).abs() <= 1.5 * error(exact.log2()));
        assert!((f64::from(fast::log10(x)) - exact.log10()).abs() <= error(exact.log10()));
    }
    sweep(0.5, 2.0, fast::ln, f64::ln, absolute(4e-7));
    let ends = [
        fast::ln(2.0_f32.powi(-64)),
        fast::ln(2.0_f32.powi(63).next_down()),
    ];
    for low in [0.0, -1.0, f32::NEG_INFINITY, f32::MIN_POSITIVE] {
        assert_eq!(fast::ln(low), ends[0]);
    }
    for high in [2.0_f32.powi(63), f32::MAX, f32::INFINITY] {
        assert_eq!(fast::ln(high), ends[1]);
    }
}

#[test]
fn roots_and_angles() {
    sweep(0.0, 1e6, fast::sqrt, f64::sqrt, relative(3e-7));
    for radius in [1e-15, 1.0, 1e15] {
        sweep(
            -3.1,
            3.1,
            |a| fast::atan2(radius * a.sin(), radius * a.cos()),
            |a| a,
            absolute(1e-6),
        );
        sweep(
            -3.1,
            3.1,
            |a| fast::hypot(radius * a.sin(), radius * a.cos()),
            |_| f64::from(radius),
            relative(6e-7),
        );
    }
}

#[test]
fn operands_of_very_different_size() {
    let (pi, half) = (HALF_TURN, HALF_TURN / 2.0);
    assert_eq!(fast::hypot(1e-15, -3.0), 3.0);
    assert_eq!(fast::hypot(0.0, 5.0), 5.0);
    assert_eq!(fast::hypot(0.0, 0.0), 0.0);
    assert_eq!(fast::atan2(0.0, 0.0), 0.0);
    for (y, x, angle) in [
        (1.0, 1e-15, half),
        (-1.0, 0.0, -half),
        (1e-15, 1.0, 0.0),
        (1e-15, -1.0, pi),
        (-1e-15, -1.0, -pi),
        (0.0, -5.0, pi),
    ] {
        assert_eq!(fast::atan2(y, x), angle, "atan2({y}, {x})");
    }
}
