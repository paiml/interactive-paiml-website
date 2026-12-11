//! N29a (`sir-epidemic-rk4`): SIR input validation and `R0 = beta / gamma`.
//! States `[s, i, r]` are population fractions. Invalid input returns a [`SirError`].
//! Declared domain: `beta`, `gamma` in `[0.001, 100]`; `step` in `[0.001, 1]`; `steps` in `1..=100000`; initial `s, i, r` in `[0, 1]`, `|s + i + r - 1| <= 1e-12`.
//! Error precedence (the first failing row is reported):
//!
//! | Row | Check, in field order                                  | Error                  |
//! |-----|--------------------------------------------------------|------------------------|
//! | 1   | not finite: beta, gamma, step, s, i, r                 | `NonFinite(Real)`      |
//! | 2   | outside range: beta, gamma, step, steps, s, i, r       | `OutOfRange(Field)`    |
//! | 3   | initial fractions differ from 1 by more than 1e-12     | `StateSum`             |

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

/// Failure of the SIR kernel. Variants follow rows 1 to 3 of the precedence table in the module doc.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SirError {
    /// Row 1: the first NaN or infinite real input.
    NonFinite(Real),
    /// Row 2: the first finite input outside its declared range.
    OutOfRange(Field),
    /// Row 3: every input is in range, but the initial fractions do not sum to 1.
    StateSum,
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

    #[test]
    fn refusals_and_boundaries() {
        const I0: [f64; 3] = [0.5, 0.5, 0.0];
        const ONE: [f64; 3] = [1.0, 0.0, 0.0];
        const NAN_S: [f64; 3] = [f64::NAN, 2.0, 0.0];
        const NAN_I: [f64; 3] = [0.5, f64::NAN, 0.0];
        const NAN_R: [f64; 3] = [0.5, 0.5, f64::NAN];
        const NAN_SI: [f64; 3] = [f64::NAN, f64::NAN, 0.0];
        let cases: [Case; 26] = [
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
        ];
        for (i, (b, g, h, n, init, want)) in cases.into_iter().enumerate() {
            assert_eq!(validate(b, g, h, n, init), want, "case {i}");
        }
        assert_eq!(r0(3.0, 1.5), Ok(2.0));
        assert_eq!(r0(f64::NAN, 1.0), Err(E::NonFinite(Real::Beta)));
        assert_eq!(r0(1.0, 0.0), Err(E::OutOfRange(F::Gamma)));
    }
}
