//! N29a (`sir-epidemic-rk4`): SIR epidemic, fixed-step classical RK4, and `R0 = beta / gamma`.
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
//! | 4   | a stage leaves `[-1, 2]^3` at step n (in domain, e.g. beta 100) | `Diverged { step: n }` |
//!
//! Bound, for every `n` (`K = 4 beta + 2 gamma`, `M = 5 + K/4`, so `M = 155` at the declared max): base `|y_0|_inf <= 1 <= M`.
//! Step: checked stages have `|k_2|, |k_3|, |k_4| <= K`, and `y_{n+1} = (y2 + 2 y3 + y4)/3 - y_n/3 + h k_4/6`, so `|y_{n+1}|_inf <= 8/3 + K/6 + M/3 = M - 2/3` (`h <= 1`).
//! The `2/3` slack absorbs rounding. So `|y_n|_inf <= M`, `|k_1| <= K_M = beta M^2 + gamma M`, and no value is NaN or inf.
//! Conservation: each derivative triple sums to zero; rounding adds at most `17 u K_M + 6 u` per step (`u = eps / 2`), so `|sum_n - sum_0| <= (8.5 K_M + 3) n eps`.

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

/// Trajectory of `steps + 1` states `[s, i, r]` from `init`, advanced by fixed-step RK4.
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
        let at = |a: f64, k: [f64; 3]| core::array::from_fn(|c| y[c] + a * k[c]);
        let k1 = deriv(beta, gamma, y);
        let k2 = deriv(beta, gamma, bounded(at(step / 2.0, k1), n)?);
        let k3 = deriv(beta, gamma, bounded(at(step / 2.0, k2), n)?);
        let k4 = deriv(beta, gamma, bounded(at(step, k3), n)?);
        let sum = |c: usize| k1[c] + 2.0 * k2[c] + 2.0 * k3[c] + k4[c];
        y = core::array::from_fn(|c| y[c] + step / 6.0 * sum(c));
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

    #[test]
    fn one_step_is_the_three_eighths_factor() {
        // s = 0 zeroes beta s i for every beta in domain. gamma h = 1 gives 3/8: i = 3/16, r = 13/16.
        let t = integrate(0.001, 1.0, 1.0, 1, [0.0, 0.5, 0.5]).unwrap();
        assert_eq!(t[1][0], 0.0);
        assert!((t[1][1] - 3.0 / 16.0).abs() < 1e-12);
        assert!((t[1][2] - 13.0 / 16.0).abs() < 1e-12);
    }

    #[test]
    fn no_infection_never_changes() {
        let t = integrate(2.0, 1.0, 0.5, 10, [1.0, 0.0, 0.0]).unwrap();
        assert!(t.iter().all(|y| *y == [1.0, 0.0, 0.0]));
    }

    #[test]
    fn basic_reproduction_number() {
        assert_eq!(r0(3.0, 1.5), Ok(2.0));
        assert_eq!(r0(f64::NAN, 1.0), Err(E::NonFinite(Real::Beta)));
        assert_eq!(r0(1.0, 0.0), Err(E::OutOfRange(F::Gamma)));
    }

    #[test]
    fn drift_stays_inside_the_stated_bound() {
        let (beta, gamma, n) = (2.0, 1.0, 200);
        let t = integrate(beta, gamma, 0.1, n, [0.9, 0.1, 0.0]).unwrap();
        let sum = |y: &[f64; 3]| y[0] + y[1] + y[2];
        let drift = (sum(&t[n]) - sum(&t[0])).abs();
        // K_M = 2 * 155^2 + 155 = 48205, so the bound is (8.5 * 48205 + 3) * 200 + 10 = 81949110 eps.
        let k_m = beta * 155.0 * 155.0 + gamma * 155.0;
        let bound = ((8.5 * k_m + 3.0) * n as f64 + 10.0) * f64::EPSILON;
        assert!(drift <= bound, "drift {drift} > bound {bound}");
    }

    #[test]
    fn invalid_input_table() {
        const I0: [f64; 3] = [0.5, 0.5, 0.0];
        const NAN_S: [f64; 3] = [f64::NAN, 2.0, 0.0];
        const NAN_I: [f64; 3] = [0.5, f64::NAN, 0.0];
        const NAN_R: [f64; 3] = [0.5, 0.5, f64::NAN];
        let cases: [(f64, f64, f64, usize, [f64; 3], E); 17] = [
            (f64::NAN, 0.0, 0.5, 0, I0, E::NonFinite(Real::Beta)),
            (2.0, f64::NAN, 0.5, 10, I0, E::NonFinite(Real::Gamma)),
            (2.0, 1.0, f64::INFINITY, 10, I0, E::NonFinite(Real::Step)),
            (2.0, 1.0, 0.5, 10, NAN_S, E::NonFinite(Real::S)),
            (2.0, 1.0, 0.5, 10, NAN_I, E::NonFinite(Real::I)),
            (2.0, 1.0, 0.5, 10, NAN_R, E::NonFinite(Real::R)),
            (0.0, 1.0, 0.5, 10, I0, E::OutOfRange(F::Beta)),
            (2.0, 1.0, 0.5, 0, I0, E::OutOfRange(F::Steps)),
            (2.0, 1.0, 0.5, 100_001, I0, E::OutOfRange(F::Steps)),
            (2.0, 1.0, 1.5, 10, I0, E::OutOfRange(F::Step)),
            (2.0, 1.0, 0.5, 10, [2.0, 0.0, -1.0], E::OutOfRange(F::S)),
            (2.0, 1.0, 0.5, 10, [0.0, 1.5, 0.0], E::OutOfRange(F::I)),
            (2.0, 1.0, 0.5, 10, [0.0, 0.0, -1.0], E::OutOfRange(F::R)),
            (2.0, 1.0, 0.5, 10, [0.5, 0.5, 0.5], E::StateSum),
            (100.0, 1.0, 1.0, 10, I0, E::Diverged { step: 1 }),
            (10.0, 0.001, 1.0, 10, I0, E::Diverged { step: 1 }),
            (6.0, 0.001, 1.0, 10, I0, E::Diverged { step: 1 }),
        ];
        for (b, g, h, n, init, want) in cases {
            assert_eq!(integrate(b, g, h, n, init), Err(want));
        }
    }
}
