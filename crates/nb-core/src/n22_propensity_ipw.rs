//! N22 (`propensity-score-ipw-balance`): inverse-probability weights and weighted group
//! means. Bad input returns an [`IpwError`]; nothing panics.
//!
//! Domain. `ipw_weights`: propensities in (0, 1); a treated propensity is at least `1e-100`,
//! so a treated weight is at most `1e100 (1 + 2^-52)`; control weights `1/(1-p)` lie in
//! `[1, 2^53]`. `weighted_group_means`: values are `0`
//! or have magnitude in `[1e-100, 1e100]`; weights are in `[1e-100, 2e100]` (every
//! `ipw_weights` output qualifies); at most 100000 units.
//!
//! Precedence, one table for both functions. The first matching row wins; "first" is in slice order.
//!
//! | # | check | error |
//! |---|-------|-------|
//! | 1 | slices differ in length | `LengthMismatch` |
//! | 2 | every slice is empty | `Empty` |
//! | 3 | more than 100000 units (means) | `TooManyUnits` |
//! | 4 | propensity NaN or not in (0, 1) | `PropensityOutOfRange` |
//! | 5 | treated propensity below `1e-100` | `OutOfRange` |
//! | 6 | value or weight NaN or infinite (means) | `NonFinite` |
//! | 7 | value outside `{0} U [1e-100, 1e100]`, then weight outside `[1e-100, 2e100]` (means) | `ValueOutOfRange` |
//! | 8 | a group has no units (means) | `EmptyGroup` |
//!
//! Error bound. Per group, with `M = sum |w x|` and `B = sum w`, the result `R` satisfies
//! `|R - mu| <= 10 2^-53 M / B`, where `mu` is the exact mean. Neumaier sums (`csum`) err by at
//! most `2u|s| + gamma_n^2 sum |a_i|`, `u = 2^-53`, `gamma_n = nu / (1 - nu)`; for `n <= 100000`
//! that is at most `3u sum |a_i|`.
//!
//! Normal range. Nonzero values and weights have magnitude in `[1e-100, 2e100]`, so each product
//! is about `1e-200` to `2e200` (or zero): normal, no overflow. Sums of at most 100000 such terms
//! stay below `2e205`; denominators are sums of weights, at least `1e-100`.

const LO: f64 = 1e-100;
const HI: f64 = 1e100;
const HI_WEIGHT: f64 = 2e100;
const MAX_N: usize = 100_000;

/// Errors; see the precedence table in the module doc.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum IpwError {
    /// Every slice is empty (length 0).
    Empty,
    /// Two slices differ in length; `expected` is the first slice's length.
    LengthMismatch { expected: usize, found: usize },
    /// `ipw_weights`: a propensity that is NaN or not in (0, 1).
    PropensityOutOfRange(f64),
    /// `ipw_weights`: a treated propensity below `1e-100`.
    OutOfRange(f64),
    /// `weighted_group_means`: a value or weight that is NaN or infinite.
    NonFinite,
    /// `weighted_group_means`: more than 100000 units; carries the unit count.
    TooManyUnits(usize),
    /// `weighted_group_means`: a value outside `{0} U [1e-100, 1e100]`, or a weight outside
    /// `[1e-100, 2e100]`; carries the first such value (values are checked before weights).
    ValueOutOfRange(f64),
    /// `weighted_group_means`: a group (treated or control) has no units.
    EmptyGroup,
}

/// Inverse-probability weights: `1 / p` for treated units, `1 / (1 - p)` for controls.
pub fn ipw_weights(propensity: &[f64], treated: &[bool]) -> Result<Vec<f64>, IpwError> {
    check_len(propensity.len(), treated.len())?;
    if propensity.is_empty() {
        return Err(IpwError::Empty);
    }
    if let Some(&p) = propensity.iter().find(|&&p| !is_prob(p)) {
        return Err(IpwError::PropensityOutOfRange(p));
    }
    if let Some((&p, _)) = propensity.iter().zip(treated).find(|&(&p, &t)| t && p < LO) {
        return Err(IpwError::OutOfRange(p));
    }
    let inv = |p: f64, t: bool| if t { 1.0 / p } else { 1.0 / (1.0 - p) };
    Ok(propensity
        .iter()
        .zip(treated)
        .map(|(&p, &t)| inv(p, t))
        .collect())
}

/// Weighted means of `v` over the treated group and the control group, under weights `w`.
pub fn weighted_group_means(v: &[f64], t: &[bool], w: &[f64]) -> Result<(f64, f64), IpwError> {
    check_shape(v.len(), t.len(), w.len())?;
    check_values(v, w)?;
    Ok((group_mean(v, t, w, true)?, group_mean(v, t, w, false)?))
}

fn is_prob(p: f64) -> bool {
    p > 0.0 && p < 1.0
}

fn check_len(expected: usize, found: usize) -> Result<(), IpwError> {
    if expected == found {
        Ok(())
    } else {
        Err(IpwError::LengthMismatch { expected, found })
    }
}

/// Rows 1 to 3 of the table.
fn check_shape(n: usize, nt: usize, nw: usize) -> Result<(), IpwError> {
    check_len(n, nt)?;
    check_len(n, nw)?;
    if n == 0 {
        return Err(IpwError::Empty);
    }
    if n > MAX_N {
        return Err(IpwError::TooManyUnits(n));
    }
    Ok(())
}

/// Rows 6 and 7 of the table.
fn check_values(v: &[f64], w: &[f64]) -> Result<(), IpwError> {
    if v.iter().chain(w).any(|x| !x.is_finite()) {
        return Err(IpwError::NonFinite);
    }
    if let Some(&x) = v.iter().find(|&&x| !value_ok(x)) {
        return Err(IpwError::ValueOutOfRange(x));
    }
    if let Some(&x) = w.iter().find(|&&x| !(LO..=HI_WEIGHT).contains(&x)) {
        return Err(IpwError::ValueOutOfRange(x));
    }
    Ok(())
}

/// Zero is accepted; any other value must have magnitude in `[1e-100, 1e100]`.
fn value_ok(x: f64) -> bool {
    x == 0.0 || (LO..=HI).contains(&x.abs())
}

/// Row 8 of the table, then the mean `sum(w x) / sum(w)` of one group.
fn group_mean(v: &[f64], t: &[bool], w: &[f64], want: bool) -> Result<f64, IpwError> {
    let pairs: Vec<(f64, f64)> = v
        .iter()
        .zip(t)
        .zip(w)
        .filter(|((_, &g), _)| g == want)
        .map(|((&x, _), &wt)| (x, wt))
        .collect();
    if pairs.is_empty() {
        return Err(IpwError::EmptyGroup);
    }
    let num = csum(pairs.iter().map(|&(x, wt)| wt * x));
    let den = csum(pairs.iter().map(|&(_, wt)| wt));
    Ok(num / den)
}

/// Neumaier compensated sum: `c` collects the low-order bits that `s` drops.
fn csum(terms: impl Iterator<Item = f64>) -> f64 {
    let (mut s, mut c) = (0.0, 0.0);
    for x in terms {
        let t = s + x;
        c += if s.abs() >= x.abs() {
            (s - t) + x
        } else {
            (x - t) + s
        };
        s = t;
    }
    s + c
}

#[cfg(test)]
mod tests {
    use super::IpwError::*;
    use super::*;

    /// (values, treated, weights, expected error or None for Ok).
    type Case<'a> = (&'a [f64], &'a [bool], &'a [f64], Option<IpwError>);

    fn close(a: f64, b: f64) -> bool {
        (a - b).abs() <= 1e-12 * b.abs() // relative: an absolute tolerance cannot tell 1e-100 from 0
    }

    #[test]
    fn weights_and_propensity_refusals() {
        let w = ipw_weights(&[0.5, 0.25, 0.8], &[true, false, true]).unwrap();
        assert!(close(w[0], 2.0) && close(w[1], 4.0 / 3.0) && close(w[2], 1.25));
        let lm = |expected, found| Err(LengthMismatch { expected, found });
        assert_eq!(ipw_weights(&[], &[]), Err(Empty));
        assert_eq!(ipw_weights(&[], &[true]), lm(0, 1));
        assert_eq!(ipw_weights(&[0.5], &[true, false]), lm(1, 2));
        for p in [0.0, 1.0, -0.1, 1.5, f64::NAN, f64::INFINITY] {
            assert!(matches!(
                ipw_weights(&[p], &[false]),
                Err(PropensityOutOfRange(_))
            ));
        }
        // 9.999999999999999e-101 is the f64 just below 1e-100.
        for p in [5e-324, 1e-101, 9.999999999999999e-101] {
            assert!(matches!(ipw_weights(&[p], &[true]), Err(OutOfRange(_))));
        }
        // Row 4 beats row 5: 1.5 is refused after a tiny treated p.
        assert_eq!(
            ipw_weights(&[1e-101, 1.5], &[true, true]),
            Err(PropensityOutOfRange(1.5))
        );
        // Treated 1e-100 gives 1e100; control 1 - 2^-53 gives 2^53 (1 - p is exact); 1e-101 gives 1.
        assert!(close(ipw_weights(&[1e-100], &[true]).unwrap()[0], 1e100));
        let c = ipw_weights(&[1.0 - f64::EPSILON / 2.0, 1e-101], &[false, false]).unwrap();
        assert!(close(c[0], 9_007_199_254_740_992.0) && close(c[1], 1.0));
    }

    #[test]
    fn means_hand_values() {
        let t = [true, true, false, false];
        let run = |v: [f64; 4], w: [f64; 4]| weighted_group_means(&v, &t, &w);
        // Unit weights: treated (3 + 4) / 2 = 3.5, control (1 + 2) / 2 = 1.5.
        let (mt, mc) = run([3.0, 4.0, 1.0, 2.0], [1.0; 4]).unwrap();
        assert!(close(mt, 3.5) && close(mc, 1.5));
        // Treated weights 1 and 3: (1 * 3 + 3 * 4) / (1 + 3) = 3.75.
        let (mt, _) = run([3.0, 4.0, 1.0, 2.0], [1.0, 3.0, 1.0, 1.0]).unwrap();
        assert!(close(mt, 3.75));
        // Zero is a valid value: treated (0 + 2) / 2 = 1.
        assert!(close(run([0.0, 2.0, 1.0, 2.0], [1.0; 4]).unwrap().0, 1.0));
        // Neumaier: partial sum 1e16 absorbs the 1 and c recovers it (naive sum gives 0).
        assert!(close(csum([1e16, 1.0, -1e16].into_iter()), 1.0));
        // Other branch: at the step that drops the 1, |s| < |x|; c still recovers it.
        assert!(close(csum([1.0, 1e16, -1e16].into_iter()), 1.0));
    }

    #[test]
    fn near_top_of_domain_within_the_bound() {
        // x = fl(1e100): exact means are +-x, so the bound is 10 * 2^-53 * x.
        let x = 1e100;
        let v = [vec![x; 1000], vec![-x]].concat();
        let t = [vec![true; 1000], vec![false]].concat();
        let w = [vec![x; 1000], vec![1e-100]].concat();
        let (mt, mc) = weighted_group_means(&v, &t, &w).unwrap();
        let tol = 10.0 * (f64::EPSILON / 2.0) * x;
        assert!((mt - x).abs() <= tol && (mc + x).abs() <= tol);
    }

    #[test]
    fn domain_and_refusal_table() {
        let f = weighted_group_means;
        let (t4, t2, both) = ([true, true, false, false], [true, false], [true, true]);
        let (one, nan) = ([1.0; 4], f64::NAN);
        let (big, small, wbig) = (1.0000000001e100, 9.999999999999999e-101, 2.0000000001e100);
        let m = MAX_N + 1;
        let (ones, trues, nans, bigs) = (vec![1.0; m], vec![true; m], vec![nan; m], vec![1e300; m]);
        let short = [true];
        // Each case: (values, treated, weights, expected error or None for Ok).
        #[rustfmt::skip]
        let cases: &[Case<'_>] = &[
            (&[], &[], &[], Some(Empty)),                                              // 0 row 2
            (&[], &[true], &[], Some(LengthMismatch { expected: 0, found: 1 })),       // 1 row 1
            (&[1.0], &[true], &[], Some(LengthMismatch { expected: 1, found: 0 })),    // 2 row 1
            (&[1.0, 2.0], &[false, false], &[1.0, 1.0], Some(EmptyGroup)),             // 3 row 8 treated
            (&[1.0, 2.0], &[true, true], &[1.0, 1.0], Some(EmptyGroup)),               // 4 row 8 control
            (&[1e300, nan], &t2, &[1.0, 1.0], Some(NonFinite)),                        // 5 row 6 before 7
            (&[1.0, 1.0], &t2, &[1e-101, nan], Some(NonFinite)),                       // 6 weights
            (&[1e300, 1.0], &t2, &[1e-101, 1.0], Some(ValueOutOfRange(1e300))),        // 7 values first
            (&[1e300, 1.0], &both, &[1.0, 1.0], Some(ValueOutOfRange(1e300))),         // 8 row 7 before 8
            (&one, &t4, &[0.0, 1.0, 1.0, 1.0], Some(ValueOutOfRange(0.0))),            // 9 zero weight
            (&[1e100, 1e-100, 0.0, -1e100], &t4, &one, None),                          // 10 edges in
            (&one, &t4, &[2e100, 1e-100, 1.0, 1.0], None),                             // 11 edges in
            (&[f64::MAX, 1.0, 1.0, 1.0], &t4, &one, Some(ValueOutOfRange(f64::MAX))),  // 12 #261
            (&[big, 1.0, 1.0, 1.0], &t4, &one, Some(ValueOutOfRange(big))),            // 13 above 1e100
            (&[small, 1.0, 1.0, 1.0], &t4, &one, Some(ValueOutOfRange(small))),        // 14 below 1e-100
            (&one, &t4, &[wbig, 1.0, 1.0, 1.0], Some(ValueOutOfRange(wbig))),          // 15 above 2e100
            (&one, &t4, &[small, 1.0, 1.0, 1.0], Some(ValueOutOfRange(small))),        // 16 weight low
            (&one, &t4, &[-1.0, 1.0, 1.0, 1.0], Some(ValueOutOfRange(-1.0))),          // 17 negative
            (&bigs, &trues, &ones, Some(TooManyUnits(m))),                             // 18 row 3
            (&nans, &trues, &ones, Some(TooManyUnits(m))),                             // 19 row 3 before 6
            (&ones, &short, &ones, Some(LengthMismatch { expected: m, found: 1 })),    // 20 row 1 before 3
        ];
        for (i, &(v, tr, w, e)) in cases.iter().enumerate() {
            assert_eq!(f(v, tr, w).err(), e, "table case {i}");
        }
        // 100000 units are allowed: all ones, alternating groups, mean 1.
        let n = MAX_N;
        let tt: Vec<bool> = (0..n).map(|i| i % 2 == 0).collect();
        assert_eq!(f(&vec![1.0; n], &tt, &vec![1.0; n]), Ok((1.0, 1.0)));
    }
}
