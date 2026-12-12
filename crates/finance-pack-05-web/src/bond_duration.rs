//! F09: Bond Pricing, Macaulay/Modified Duration & Convexity (`bond-duration-convexity`).
//! Exact semi-annual fixed-income pricing in `f64` grounded in FRED DGS10 benchmarks (`US-Gov-PD`).

use crate::common::{
    check_tol, fmt_fixed2, fmt_fixed4, in_closed, parse_kv_pairs, quantize_4, reject_unknown_keys,
    req_f64, req_i32,
};

pub const FACE_VALUE: f64 = 1000.0;
pub const MIN_COUPON_PCT: f64 = 0.0;
pub const MAX_COUPON_PCT: f64 = 15.0;
pub const MIN_YTM_PCT: f64 = 0.25;
pub const MAX_YTM_PCT: f64 = 18.0;
pub const MIN_MATURITY_YR: i32 = 1;
pub const MAX_MATURITY_YR: i32 = 30;
pub const MIN_SHOCK_BPS: f64 = -400.0;
pub const MAX_SHOCK_BPS: f64 = 400.0;
pub const DERIV_STEP: f64 = 1e-5;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BondParams {
    pub coupon_pct: f64,
    pub ytm_pct: f64,
    pub maturity_yr: i32,
    pub shock_bps: f64,
}

impl Default for BondParams {
    fn default() -> Self {
        Self {
            coupon_pct: 4.2500,
            ytm_pct: 4.2100,
            maturity_yr: 10,
            shock_bps: 100.0000,
        }
    }
}

impl BondParams {
    pub fn coupon(self) -> f64 {
        self.coupon_pct / 100.0
    }

    pub fn ytm(self) -> f64 {
        self.ytm_pct / 100.0
    }

    pub fn shock_dy(self) -> f64 {
        self.shock_bps / 10_000.0
    }

    pub fn to_spec(&self) -> String {
        format!(
            "coupon_pct={}\nytm_pct={}\nmaturity_yr={}\nshock_bps={}",
            fmt_fixed4(self.coupon_pct),
            fmt_fixed4(self.ytm_pct),
            self.maturity_yr,
            fmt_fixed4(self.shock_bps),
        )
    }

    pub fn from_spec(raw: &str) -> Result<Self, String> {
        let pairs = parse_kv_pairs(raw)?;
        reject_unknown_keys(
            &pairs,
            &["coupon_pct", "ytm_pct", "maturity_yr", "shock_bps"],
        )?;
        Ok(Self {
            coupon_pct: req_f64(&pairs, "coupon_pct")?,
            ytm_pct: req_f64(&pairs, "ytm_pct")?,
            maturity_yr: req_i32(&pairs, "maturity_yr")?,
            shock_bps: req_f64(&pairs, "shock_bps")?,
        })
    }

    pub fn bounds_valid(&self) -> bool {
        in_closed(self.coupon_pct, MIN_COUPON_PCT, MAX_COUPON_PCT)
            && in_closed(self.ytm_pct, MIN_YTM_PCT, MAX_YTM_PCT)
            && (MIN_MATURITY_YR..=MAX_MATURITY_YR).contains(&self.maturity_yr)
            && in_closed(self.shock_bps, MIN_SHOCK_BPS, MAX_SHOCK_BPS)
    }
}

/// Exact semi-annual bond analytics computed in `f64`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BondMetrics {
    pub price: f64,
    pub macaulay_dur: f64,
    pub modified_dur: f64,
    pub convexity: f64,
}

/// Exact present value `P(y) = sum_{k=1}^{2T} (C/(1+y/2)^k) + F/(1+y/2)^{2T}` in `f64`.
pub fn bond_price(coupon_rate: f64, ytm: f64, maturity_yr: i32) -> f64 {
    let n = 2 * maturity_yr.max(1);
    let c = FACE_VALUE * coupon_rate * 0.5;
    let base = 1.0 + ytm * 0.5;
    let mut disc = 1.0_f64;
    let mut pv = 0.0_f64;
    for k in 1..=n {
        disc /= base;
        let cf = if k == n { c + FACE_VALUE } else { c };
        pv += cf * disc;
    }
    pv
}

/// Exact semi-annual price, Macaulay duration, Modified duration, and Convexity in `f64`.
pub fn bond_metrics(coupon_rate: f64, ytm: f64, maturity_yr: i32) -> BondMetrics {
    let n = 2 * maturity_yr.max(1);
    let c = FACE_VALUE * coupon_rate * 0.5;
    let base = 1.0 + ytm * 0.5;
    let mut disc = 1.0_f64;
    let mut price = 0.0_f64;
    let mut w_time = 0.0_f64;
    let mut w_conv = 0.0_f64;
    for k in 1..=n {
        disc /= base;
        let cf = if k == n { c + FACE_VALUE } else { c };
        let pv = cf * disc;
        let t = f64::from(k) * 0.5;
        price += pv;
        w_time += t * pv;
        w_conv += t * (t + 0.5) * pv;
    }
    let macaulay_dur = w_time / price;
    let modified_dur = macaulay_dur / base;
    let convexity = w_conv / (price * base * base);
    BondMetrics {
        price,
        macaulay_dur,
        modified_dur,
        convexity,
    }
}

/// First-order (duration-only) price change `dP_dur = -D_mod * P(y) * dy`.
pub fn duration_price_change(metrics: &BondMetrics, dy: f64) -> f64 {
    -metrics.modified_dur * metrics.price * dy
}

/// Second-order (duration + convexity) price change `dP_dc = (-D_mod * dy + 0.5 * Conv * dy^2) * P(y)`.
pub fn dur_conv_price_change(metrics: &BondMetrics, dy: f64) -> f64 {
    (-metrics.modified_dur * dy + 0.5 * metrics.convexity * dy * dy) * metrics.price
}

/// Shocked pricing comparison at `y + dy`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ShockEvaluation {
    pub exact_price: f64,
    pub lin_price: f64,
    pub quad_price: f64,
    pub err_lin: f64,
    pub err_quad: f64,
}

/// Evaluate exact, linear-duration, and duration+convexity prices at `y + dy`.
pub fn evaluate_shock(p: &BondParams, metrics: &BondMetrics, dy: f64) -> ShockEvaluation {
    let exact_price = bond_price(p.coupon(), p.ytm() + dy, p.maturity_yr);
    let lin_price = metrics.price + duration_price_change(metrics, dy);
    let quad_price = metrics.price + dur_conv_price_change(metrics, dy);
    ShockEvaluation {
        exact_price,
        lin_price,
        quad_price,
        err_lin: exact_price - lin_price,
        err_quad: exact_price - quad_price,
    }
}

#[repr(usize)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BondPreset {
    Treasury2024 = 0,
    ZlbUltraLong2020 = 1,
    RateHikeShock2022 = 2,
    Volcker1981 = 3,
    ZeroCouponStrip20Y = 4,
}

pub const ALL_BOND_PRESETS: [BondPreset; 5] = [
    BondPreset::Treasury2024,
    BondPreset::ZlbUltraLong2020,
    BondPreset::RateHikeShock2022,
    BondPreset::Volcker1981,
    BondPreset::ZeroCouponStrip20Y,
];

const PRESET_SPECS: [(&str, BondParams); 5] = [
    (
        "2024 10Y Treasury (4.25% / 4.21%)",
        BondParams {
            coupon_pct: 4.2500,
            ytm_pct: 4.2100,
            maturity_yr: 10,
            shock_bps: 100.0000,
        },
    ),
    (
        "2020 ZLB 30Y Ultra-Long (1.25% / 0.89%)",
        BondParams {
            coupon_pct: 1.2500,
            ytm_pct: 0.8900,
            maturity_yr: 30,
            shock_bps: 150.0000,
        },
    ),
    (
        "2022 Rate-Hike Shock (+250 bps)",
        BondParams {
            coupon_pct: 1.5000,
            ytm_pct: 1.5100,
            maturity_yr: 10,
            shock_bps: 250.0000,
        },
    ),
    (
        "1981 Volcker 10Y (13.75% / 13.92%)",
        BondParams {
            coupon_pct: 13.7500,
            ytm_pct: 13.9200,
            maturity_yr: 10,
            shock_bps: -200.0000,
        },
    ),
    (
        "Zero-Coupon 20Y STRIP (0% / 4.50%)",
        BondParams {
            coupon_pct: 0.0000,
            ytm_pct: 4.5000,
            maturity_yr: 20,
            shock_bps: 150.0000,
        },
    ),
];

impl BondPreset {
    pub fn from_index(idx: usize) -> Self {
        ALL_BOND_PRESETS[idx % ALL_BOND_PRESETS.len()]
    }

    pub const fn index(self) -> usize {
        self as usize
    }

    pub fn label(self) -> &'static str {
        PRESET_SPECS[self as usize].0
    }

    pub fn next(self) -> Self {
        Self::from_index(self.index() + 1)
    }

    pub fn initial_params(self) -> BondParams {
        PRESET_SPECS[self as usize].1
    }
}

#[derive(Clone, Debug)]
pub struct BondDurationSim {
    pub params: BondParams,
    pub preset: BondPreset,
    pub cursor_bps: f64,
    pub phase_sec: f64,
    pub steps: u64,
}

impl BondDurationSim {
    pub fn new(preset: BondPreset) -> Self {
        let params = preset.initial_params();
        Self {
            cursor_bps: params.shock_bps.clamp(-300.0, 300.0),
            params,
            preset,
            phase_sec: 0.0,
            steps: 0,
        }
    }

    pub fn reset(&mut self) {
        let pr = self.preset;
        *self = Self::new(pr);
    }

    pub fn select_preset(&mut self, preset: BondPreset) {
        self.preset = preset;
        self.reset();
    }

    pub fn cycle_scenario(&mut self) {
        self.preset = self.preset.next();
        self.reset();
    }

    pub fn apply_params(&mut self, params: BondParams) {
        self.params = params;
        if params.shock_bps.is_finite() {
            self.cursor_bps = params.shock_bps.clamp(-300.0, 300.0);
        }
    }

    pub fn step(&mut self, dt_sec: f64) {
        if !dt_sec.is_finite() || dt_sec <= 0.0 {
            return;
        }
        self.steps = self.steps.saturating_add(1);
        self.phase_sec += dt_sec.min(0.1);
        let sweep = (self.phase_sec * 0.45).sin();
        self.cursor_bps = sweep * 260.0;
    }

    pub fn check_contract(&self) -> Result<(BondMetrics, ShockEvaluation), String> {
        let p = &self.params;
        if !p.bounds_valid() {
            return Err("coupon [0,15], ytm [0.25,18], maturity [1,30], shock [-400,400]".into());
        }
        let m = bond_metrics(p.coupon(), p.ytm(), p.maturity_yr);
        let p_plus = bond_price(p.coupon(), p.ytm() + DERIV_STEP, p.maturity_yr);
        let p_minus = bond_price(p.coupon(), p.ytm() - DERIV_STEP, p.maturity_yr);
        let num_deriv = (p_plus - p_minus) / (2.0 * DERIV_STEP);
        let deriv_rel_err = (num_deriv + m.modified_dur * m.price).abs() / m.price;
        let deriv_ok = deriv_rel_err.is_finite() && deriv_rel_err <= 1e-6;
        check_tol(deriv_ok, "modified duration numerical derivative mismatch")?;
        let ev = evaluate_shock(p, &m, p.shock_dy());
        let taylor_ok = ev.err_quad.is_finite()
            && ev.err_lin.is_finite()
            && ev.err_quad.abs() <= ev.err_lin.abs() + 1e-9;
        check_tol(taylor_ok, "second-order Taylor error bound violated")?;
        Ok((m, ev))
    }

    pub fn invariant_ok(&self) -> bool {
        self.check_contract().is_ok()
    }

    pub fn invariant_text(&self) -> String {
        match self.check_contract() {
            Ok((m, ev)) => format!(
                "OK: P=${} D_mac={}y D_mod={} Conv={} | |err_dc|=${} <= |err_dur|=${}",
                fmt_fixed2(m.price),
                fmt_fixed2(m.macaulay_dur),
                fmt_fixed2(m.modified_dur),
                fmt_fixed2(m.convexity),
                fmt_fixed2(ev.err_quad.abs()),
                fmt_fixed2(ev.err_lin.abs()),
            ),
            Err(msg) => format!("FALSIFIED: {msg}"),
        }
    }

    pub fn metric_text(&self) -> String {
        if !self.params.bounds_valid() {
            return "F09 BOND: out-of-domain parameters (use Repair)".into();
        }
        let m = bond_metrics(
            self.params.coupon(),
            self.params.ytm(),
            self.params.maturity_yr,
        );
        let ev = evaluate_shock(&self.params, &m, self.params.shock_dy());
        format!(
            "P=${} | P(y+dy)=${} | Dur=${} | Dur+Conv=${} | ConvGap=${}",
            fmt_fixed2(m.price),
            fmt_fixed2(ev.exact_price),
            fmt_fixed2(ev.lin_price),
            fmt_fixed2(ev.quad_price),
            fmt_fixed2(ev.err_lin),
        )
    }
}

fn clamp_or_default(v: f64, lo: f64, hi: f64, fallback: f64) -> f64 {
    quantize_4(if v.is_finite() {
        v.clamp(lo, hi)
    } else {
        fallback
    })
}

/// Project out-of-bounds/NaN/Inf bond parameters back onto the valid fixed-income domain.
pub fn project_and_recover(p: &mut BondParams, sim: &mut BondDurationSim) {
    let d = BondParams::default();
    p.coupon_pct = clamp_or_default(p.coupon_pct, MIN_COUPON_PCT, MAX_COUPON_PCT, d.coupon_pct);
    p.ytm_pct = clamp_or_default(p.ytm_pct, MIN_YTM_PCT, MAX_YTM_PCT, d.ytm_pct);
    p.maturity_yr = p.maturity_yr.clamp(MIN_MATURITY_YR, MAX_MATURITY_YR);
    p.shock_bps = clamp_or_default(p.shock_bps, MIN_SHOCK_BPS, MAX_SHOCK_BPS, d.shock_bps);
    sim.apply_params(*p);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn par_bond_and_zero_coupon_exact_identities_hold() {
        // Par bond: coupon == ytm => P(y) == 1000.0 exactly.
        let p_par = bond_price(0.05, 0.05, 10);
        assert!((p_par - FACE_VALUE).abs() < 1e-9);

        // Zero-coupon 20Y STRIP: Macaulay duration == maturity_yr == 20.0 exactly.
        let m_zero = bond_metrics(0.0, 0.045, 20);
        assert!((m_zero.macaulay_dur - 20.0).abs() < 1e-12);
        let expected_mod = 20.0 / (1.0 + 0.045 / 2.0);
        assert!((m_zero.modified_dur - expected_mod).abs() < 1e-12);
        let expected_conv = 20.0 * 20.5 / (1.0_f64 + 0.045 / 2.0).powi(2);
        assert!((m_zero.convexity - expected_conv).abs() < 1e-10);
    }

    #[test]
    fn all_five_fred_dgs10_presets_satisfy_contract_and_taylor_bound() {
        for (idx, &preset) in ALL_BOND_PRESETS.iter().enumerate() {
            assert_eq!(BondPreset::from_index(idx), preset);
            assert_eq!(preset.index(), idx);
            assert!(!preset.label().is_empty());

            let sim = BondDurationSim::new(preset);
            let (m, ev) = sim.check_contract().expect("preset satisfies contract");
            assert!(m.price > 0.0 && m.macaulay_dur > 0.0 && m.convexity > 0.0);
            assert!(ev.err_quad.abs() < ev.err_lin.abs());
            assert!(sim.invariant_ok());
            assert!(sim.invariant_text().starts_with("OK:"));
            assert!(sim.metric_text().contains("ConvGap="));
        }
    }

    #[test]
    fn spec_roundtrip_validation_step_and_repair_work() {
        let mut sim = BondDurationSim::new(BondPreset::Treasury2024);
        let spec = sim.params.to_spec();
        let parsed = BondParams::from_spec(&spec).expect("valid spec");
        assert_eq!(parsed, sim.params);
        assert!(BondParams::from_spec("unknown=1").is_err());

        sim.step(0.0);
        sim.step(f64::NAN);
        assert_eq!(sim.steps, 0);
        sim.step(0.05);
        assert_eq!(sim.steps, 1);

        sim.select_preset(BondPreset::Volcker1981);
        assert_eq!(sim.preset, BondPreset::Volcker1981);
        sim.cycle_scenario();
        assert_eq!(sim.preset, BondPreset::ZeroCouponStrip20Y);
        sim.reset();
        assert_eq!(sim.preset, BondPreset::ZeroCouponStrip20Y);

        // Falsification via out-of-bounds and NaN/Inf values
        sim.apply_params(BondParams {
            shock_bps: f64::NAN,
            ..BondParams::default()
        });
        assert!(!sim.invariant_ok());
        let bad = BondParams {
            coupon_pct: f64::NAN,
            ytm_pct: 25.0,
            maturity_yr: 0,
            shock_bps: -900.0,
        };
        sim.apply_params(bad);
        assert!(!sim.invariant_ok());
        assert!(sim.invariant_text().starts_with("FALSIFIED:"));
        assert!(sim.metric_text().contains("out-of-domain"));

        let mut repaired = sim.params;
        project_and_recover(&mut repaired, &mut sim);
        assert_eq!(repaired.coupon_pct, 4.25);
        assert_eq!(repaired.ytm_pct, MAX_YTM_PCT);
        assert_eq!(repaired.maturity_yr, MIN_MATURITY_YR);
        assert_eq!(repaired.shock_bps, MIN_SHOCK_BPS);
        assert!(sim.invariant_ok());
    }
}

#[cfg(test)]
mod bounds_edge_tests {
    use super::*;

    fn make_params(c: f64, y: f64, m: i32, s: f64) -> BondParams {
        BondParams {
            coupon_pct: c,
            ytm_pct: y,
            maturity_yr: m,
            shock_bps: s,
        }
    }

    #[test]
    fn bounds_valid_accepts_exact_edges_and_rejects_just_outside() {
        let inside = [
            make_params(0.0, 9.0, 15, 0.0),
            make_params(15.0, 9.0, 15, 0.0),
            make_params(7.5, 0.25, 15, 0.0),
            make_params(7.5, 18.0, 15, 0.0),
            make_params(7.5, 9.0, 1, 0.0),
            make_params(7.5, 9.0, 30, 0.0),
            make_params(7.5, 9.0, 15, -400.0),
            make_params(7.5, 9.0, 15, 400.0),
        ];
        let outside = [
            make_params(15.001, 9.0, 15, 0.0),
            make_params(7.5, 0.2499, 15, 0.0),
            make_params(7.5, 9.0, 0, 0.0),
            make_params(7.5, 9.0, 31, 0.0),
            make_params(7.5, 9.0, 15, 400.001),
        ];
        assert!(inside.iter().all(BondParams::bounds_valid));
        assert!(outside.iter().all(|p| !p.bounds_valid()));
    }
}

#[cfg(test)]
mod shock_cursor_clamp_tests {
    use super::*;

    fn cursor_after_apply(shock_bps: f64) -> f64 {
        let mut sim = BondDurationSim::new(BondPreset::Treasury2024);
        sim.apply_params(BondParams {
            shock_bps,
            ..BondParams::default()
        });
        sim.cursor_bps
    }

    #[test]
    fn upper_clamp_at_300_and_one_step_either_side() {
        assert!((cursor_after_apply(300.0) - 300.0).abs() < 1e-9);
        assert!((cursor_after_apply(300.5) - 300.0).abs() < 1e-9);
        assert!((cursor_after_apply(299.5) - 299.5).abs() < 1e-9);
    }

    #[test]
    fn lower_clamp_at_minus_300_and_one_step_either_side() {
        assert!((cursor_after_apply(-300.0) + 300.0).abs() < 1e-9);
        assert!((cursor_after_apply(-300.5) + 300.0).abs() < 1e-9);
        assert!((cursor_after_apply(-299.5) + 299.5).abs() < 1e-9);
    }
}
