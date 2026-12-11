//! N29a (`sir-epidemic-rk4`): SIR input validation, fixed-step RK4 integration, and `R0 = beta / gamma`.
//! States `[s, i, r]` are population fractions. Invalid input returns a [`SirError`].
//! Dynamics: `ds/dt = -beta s i`, `di/dt = beta s i - gamma i`, `dr/dt = gamma i`.
//! Declared domain: `beta`, `gamma` in `[0.001, 100]`; `step` in `[0.001, 1]`; `steps` in `1..=100000`; initial `s, i, r` in `[0, 1]`, `|s + i + r - 1| <= 1e-12`.
//! Error precedence (the first failing row is reported):
//!
//! | Row | Check, in field order                                  | Error                  |
//! |-----|--------------------------------------------------------|------------------------|
//! | 1   | not finite: beta, gamma, step, s, i, r                 | `NonFinite(Real)`      |
//! | 2   | outside range: beta, gamma, step, steps, s, i, r       | `OutOfRange(Field)`    |
//! | 3   | initial fractions differ from 1 by more than 1e-12     | `StateSum`             |
//! | 4   | a stage leaves `[-1, 2]^3` at step n (e.g. beta 100)   | `Diverged { step: n }` |
//!
//! Error bound. Let `K = 4 beta + 2 gamma` and `M = 5 + K/4` (`M = 155` at the declared max). Claim: every accepted `|y_n|_inf <= M`.
//! Induction. Base: `|y_0|_inf <= 1 <= M`. Step: the checked stages are `z2 = y + h k1/2`, `z3 = y + h k2/2`, `z4 = y + h k3`, each in `[-1, 2]^3`, so `|z|_inf <= 2`, and `k2`, `k3`, `k4` (evaluated there) have `|k|_inf <= K`.
//! Expanding the stages gives `y_{n+1} = (z2 + 2 z3 + z4)/3 - y_n/3 + h k4/6`, so `|y_{n+1}|_inf <= 8/3 + M/3 + K/6 = M - 2/3` (using `h <= 1`).
//! The bound `M - 2/3` is proved in exact arithmetic; rounding per step is far below the `2/3` slack, so `|y_{n+1}|_inf <= M` holds in floating point too, and no value is NaN or inf.
//! Conservation: each derivative triple sums to zero, so `s + i + r` is invariant in exact arithmetic; floating-point drift is tested, not bounded.

/// A real input, reported by [`SirError::NonFinite`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Real {
    Beta,
    Gamma,
    Step,
    S,
    I,
    R,
}

/// An input, reported by [`SirError::OutOfRange`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Field {
    Beta,
    Gamma,
    Step,
    Steps,
    S,
    I,
    R,
}

/// Failure of the SIR kernel. Variants follow the precedence table in the module doc.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SirError {
    /// Row 1: the first NaN or infinite real input.
    NonFinite(Real),
    /// Row 2: the first finite input outside its declared range.
    OutOfRange(Field),
    /// Row 3: every input is in range, but the initial fractions do not sum to 1.
    StateSum,
    /// Row 4: valid inputs, but a stage left `[-1, 2]^3` at 1-based `step`.
    Diverged { step: usize },
}

/// Rows 1 to 3 of the precedence table.
fn validate(beta: f64, gamma: f64, step: f64, steps: usize, y0: [f64; 3]) -> Result<(), SirError> {
    let reals = [
        (Real::Beta, beta),
        (Real::Gamma, gamma),
        (Real::Step, step),
        (Real::S, y0[0]),
        (Real::I, y0[1]),
        (Real::R, y0[2]),
    ];
    if let Some((real, _)) = reals.iter().find(|(_, v)| !v.is_finite()) {
        return Err(SirError::NonFinite(*real));
    }
    let in_range = [
        (Field::Beta, (0.001..=100.0).contains(&beta)),
        (Field::Gamma, (0.001..=100.0).contains(&gamma)),
        (Field::Step, (0.001..=1.0).contains(&step)),
        (Field::Steps, (1..=100_000).contains(&steps)),
        (Field::S, (0.0..=1.0).contains(&y0[0])),
        (Field::I, (0.0..=1.0).contains(&y0[1])),
        (Field::R, (0.0..=1.0).contains(&y0[2])),
    ];
    if let Some((field, _)) = in_range.iter().find(|(_, ok)| !*ok) {
        return Err(SirError::OutOfRange(*field));
    }
    if (y0.iter().sum::<f64>() - 1.0).abs() > 1e-12 {
        return Err(SirError::StateSum);
    }
    Ok(())
}

/// Right-hand side at `y`; each product and difference is one rounded operation.
fn deriv(beta: f64, gamma: f64, y: [f64; 3]) -> [f64; 3] {
    let p = beta * y[0] * y[1];
    let g = gamma * y[1];
    [-p, p - g, g]
}

/// Row 4: `y` itself while every component lies in `[-1, 2]`; otherwise `Diverged`.
fn bounded(y: [f64; 3], step: usize) -> Result<[f64; 3], SirError> {
    let inside = y.iter().all(|v| (-1.0..=2.0).contains(v));
    inside.then_some(y).ok_or(SirError::Diverged { step })
}

/// One classical RK4 step from `y`; `n` is the 1-based step number for `Diverged`.
fn rk4(beta: f64, gamma: f64, step: f64, n: usize, y: [f64; 3]) -> Result<[f64; 3], SirError> {
    let at = |a: f64, k: [f64; 3]| core::array::from_fn(|c| y[c] + a * k[c]);
    let k1 = deriv(beta, gamma, y);
    let k2 = deriv(beta, gamma, bounded(at(step / 2.0, k1), n)?);
    let k3 = deriv(beta, gamma, bounded(at(step / 2.0, k2), n)?);
    let k4 = deriv(beta, gamma, bounded(at(step, k3), n)?);
    Ok(core::array::from_fn(|c| {
        y[c] + step / 6.0 * (k1[c] + 2.0 * k2[c] + 2.0 * k3[c] + k4[c])
    }))
}

/// Trajectory of `steps + 1` states `[s, i, r]` from `init`, advanced by fixed-step RK4.
/// Fails with rows 1 to 4 of the precedence table in the module doc.
pub fn integrate(
    beta: f64,
    gamma: f64,
    step: f64,
    steps: usize,
    init: [f64; 3],
) -> Result<Vec<[f64; 3]>, SirError> {
    validate(beta, gamma, step, steps, init)?;
    let mut y = init;
    let mut out = vec![init];
    for n in 1..=steps {
        y = rk4(beta, gamma, step, n, y)?;
        out.push(y);
    }
    Ok(out)
}

/// Basic reproduction number `R0 = beta / gamma`. Only `beta` and `gamma` can fail here.
pub fn r0(beta: f64, gamma: f64) -> Result<f64, SirError> {
    validate(beta, gamma, 0.001, 1, [1.0, 0.0, 0.0])?;
    Ok(beta / gamma)
}

#[cfg(test)]
mod tests {
    use super::*;
    use Field as F;
    use SirError as E;

    type Case = (f64, f64, f64, usize, [f64; 3], Result<(), E>);

    fn oor(f: Field) -> Result<(), E> {
        Err(E::OutOfRange(f))
    }

    fn nf(r: Real) -> Result<(), E> {
        Err(E::NonFinite(r))
    }

    fn div(step: usize) -> Result<(), E> {
        Err(E::Diverged { step })
    }

    #[test]
    fn refusals_boundaries_and_divergence() {
        const I0: [f64; 3] = [0.5, 0.5, 0.0];
        const ONE: [f64; 3] = [1.0, 0.0, 0.0];
        const NAN_S: [f64; 3] = [f64::NAN, 2.0, 0.0];
        const NAN_I: [f64; 3] = [0.5, f64::NAN, 0.0];
        const NAN_R: [f64; 3] = [0.5, 0.5, f64::NAN];
        const NAN_SI: [f64; 3] = [f64::NAN, f64::NAN, 0.0];
        let cases: [Case; 32] = [
            (f64::NAN, 0.0, 0.5, 0, I0, nf(Real::Beta)),
            (2.0, f64::NAN, 0.5, 10, I0, nf(Real::Gamma)),
            (2.0, 1.0, f64::INFINITY, 10, I0, nf(Real::Step)),
            (2.0, 1.0, 0.5, 10, NAN_S, nf(Real::S)),
            (2.0, 1.0, 0.5, 10, NAN_I, nf(Real::I)),
            (2.0, 1.0, 0.5, 10, NAN_R, nf(Real::R)),
            (0.0, 1.0, 0.5, 10, I0, oor(F::Beta)),
            (2.0, 1.0, 0.5, 0, I0, oor(F::Steps)),
            (2.0, 1.0, 0.5, 100_001, I0, oor(F::Steps)),
            (2.0, 1.0, 1.5, 10, I0, oor(F::Step)),
            (2.0, 1.0, 0.5, 10, [2.0, 0.0, -1.0], oor(F::S)),
            (2.0, 1.0, 0.5, 10, [0.0, 1.5, 0.0], oor(F::I)),
            (2.0, 1.0, 0.5, 10, [0.0, 0.0, -1.0], oor(F::R)),
            (2.0, 1.0, 0.5, 10, [0.5, 0.5, 0.5], Err(E::StateSum)),
            (100.0, 1.0, 1.0, 10, [0.5, 0.5, 0.5], Err(E::StateSum)),
            (100.5, 1.0, 1.0, 10, I0, oor(F::Beta)),
            (2.0, 100.5, 0.5, 10, I0, oor(F::Gamma)),
            (2.0, 100.0, 0.5, 10, ONE, Ok(())),
            (2.0, 1.0, 0.0, 10, ONE, oor(F::Step)),
            (2.0, 1.0, 0.5, 100_000, ONE, Ok(())),
            (2.0, 1.0, 0.5, 10, [0.5, 0.5, 2e-12], Err(E::StateSum)),
            (0.0, 0.0, 0.5, 10, I0, oor(F::Beta)),
            (2.0, 0.0, 1.5, 10, I0, oor(F::Gamma)),
            (2.0, 1.0, 1.5, 0, I0, oor(F::Step)),
            (2.0, 1.0, 0.5, 10, [2.0, 1.5, 0.0], oor(F::S)),
            (2.0, 1.0, 0.5, 10, [0.0, 1.5, -1.0], oor(F::I)),
            (2.0, 1.0, 0.5, 10, NAN_SI, nf(Real::S)),
            // Row 4. Beta 100: stage 2 is (-12, 12.75, 0.25).
            (100.0, 1.0, 1.0, 10, I0, div(1)),
            // Stage 3 is (7.06, ...), gamma 0.001 keeps stage 2 inside.
            (10.0, 0.001, 1.0, 10, I0, div(1)),
            // Stage 4 is (4.28, ...); stages 2 and 3 are inside.
            (6.0, 0.001, 1.0, 10, I0, div(1)),
            // Only stage 4 leaves [-1, 2]: its r is 2.146. Stages 2 to 4 lie in [-1, 3],
            // so a bound of 3.0 instead of 2.0 would accept this step.
            (14.0, 5.5, 1.0, 1, [0.05, 0.05, 0.9], div(1)),
            // Only stage 2 leaves [-1, 2]: its s is -1.14 and its r is 2.1. Stages 3 and 4 are inside,
            // so a check that skips stage 2 would accept this step.
            (31.0, 5.0, 1.0, 1, [0.1, 0.8, 0.1], div(1)),
        ];
        for (i, (b, g, h, n, init, want)) in cases.into_iter().enumerate() {
            assert_eq!(integrate(b, g, h, n, init).map(|_| ()), want, "case {i}");
        }
        assert_eq!(r0(3.0, 1.5), Ok(2.0));
        assert_eq!(r0(f64::NAN, 1.0), Err(E::NonFinite(Real::Beta)));
        assert_eq!(r0(1.0, 0.0), Err(E::OutOfRange(F::Gamma)));
    }

    type Trial = (f64, f64, f64, usize, [f64; 3], fn(&[[f64; 3]]) -> bool);

    #[test]
    fn trajectory_checks() {
        // One step with s = 0: beta s i is zero, gamma h = 1 gives 3/8, so i = 3/16 and r = 13/16.
        // No infection: the trajectory never moves. Drift: the floating-point sum stays near its exact value.
        let trials: [Trial; 3] = [
            (0.001, 1.0, 1.0, 1, [0.0, 0.5, 0.5], |t| {
                t[1][0] == 0.0
                    && (t[1][1] - 3.0 / 16.0).abs() < 1e-12
                    && (t[1][2] - 13.0 / 16.0).abs() < 1e-12
            }),
            (2.0, 1.0, 0.5, 10, [1.0, 0.0, 0.0], |t| {
                t.iter().all(|y| *y == [1.0, 0.0, 0.0])
            }),
            (2.0, 1.0, 0.1, 200, [0.9, 0.1, 0.0], |t| {
                let sum = |y: &[f64; 3]| y[0] + y[1] + y[2];
                (sum(&t[200]) - sum(&t[0])).abs() < 1e-10
            }),
        ];
        for (i, (b, g, h, n, init, check)) in trials.into_iter().enumerate() {
            let t = integrate(b, g, h, n, init).unwrap();
            assert!(check(&t), "trial {i}");
        }
    }
}
