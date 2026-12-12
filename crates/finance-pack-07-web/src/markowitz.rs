//! F13: Markowitz Mean-Variance Efficient Frontier & Two-Fund Separation (`markowitz-efficient-frontier`).
//! Exact 3-asset (`Equities`, `Bonds`, `Real Assets / Gold`) analytical optimization in pure-Rust `f64`.

use crate::common::{
    check_tol, fmt_fixed2, fmt_fixed4, in_closed, parse_kv_pairs, quantize_4, reject_unknown_keys,
    req_f64,
};

pub type Vec3 = [f64; 3];
pub type Mat3 = [[f64; 3]; 3];

/// Annualized expected returns for `[Equities, Bonds, Real Assets / Gold]`.
pub const ASSET_MU: Vec3 = [0.105, 0.058, 0.075];
/// Fixed annualized volatilities for Bonds and Real Assets / Gold (Equities vol is a slider).
pub const BOND_VOL: f64 = 0.065;
pub const REAL_ASSET_VOL: f64 = 0.120;
/// Fixed cross-correlations with Real Assets / Gold.
pub const RHO_EQ_RA: f64 = 0.15;
pub const RHO_BD_RA: f64 = 0.10;

pub const MIN_RF_PCT: f64 = 0.0;
pub const MAX_RF_PCT: f64 = 6.0;
pub const MIN_CORR_SB: f64 = -0.60;
pub const MAX_CORR_SB: f64 = 0.85;
pub const MIN_EQ_VOL_PCT: f64 = 8.0;
pub const MAX_EQ_VOL_PCT: f64 = 30.0;
pub const MIN_TARGET_RET_PCT: f64 = 4.0;
pub const MAX_TARGET_RET_PCT: f64 = 12.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MarkowitzParams {
    pub rf_pct: f64,
    pub corr_sb: f64,
    pub eq_vol_pct: f64,
    pub target_ret_pct: f64,
}

impl Default for MarkowitzParams {
    fn default() -> Self {
        Self {
            rf_pct: 3.0000,
            corr_sb: -0.2500,
            eq_vol_pct: 16.0000,
            target_ret_pct: 8.0000,
        }
    }
}

impl MarkowitzParams {
    pub fn rf(self) -> f64 {
        self.rf_pct / 100.0
    }

    pub fn eq_vol(self) -> f64 {
        self.eq_vol_pct / 100.0
    }

    pub fn target_ret(self) -> f64 {
        self.target_ret_pct / 100.0
    }

    pub fn asset_vols(self) -> Vec3 {
        [self.eq_vol(), BOND_VOL, REAL_ASSET_VOL]
    }

    pub fn to_spec(&self) -> String {
        format!(
            "rf_pct={}\ncorr_sb={}\neq_vol_pct={}\ntarget_ret_pct={}",
            fmt_fixed4(self.rf_pct),
            fmt_fixed4(self.corr_sb),
            fmt_fixed4(self.eq_vol_pct),
            fmt_fixed4(self.target_ret_pct),
        )
    }

    pub fn from_spec(raw: &str) -> Result<Self, String> {
        let pairs = parse_kv_pairs(raw)?;
        reject_unknown_keys(
            &pairs,
            &["rf_pct", "corr_sb", "eq_vol_pct", "target_ret_pct"],
        )?;
        Ok(Self {
            rf_pct: req_f64(&pairs, "rf_pct")?,
            corr_sb: req_f64(&pairs, "corr_sb")?,
            eq_vol_pct: req_f64(&pairs, "eq_vol_pct")?,
            target_ret_pct: req_f64(&pairs, "target_ret_pct")?,
        })
    }

    pub fn bounds_valid(&self) -> bool {
        in_closed(self.rf_pct, MIN_RF_PCT, MAX_RF_PCT)
            && in_closed(self.corr_sb, MIN_CORR_SB, MAX_CORR_SB)
            && in_closed(self.eq_vol_pct, MIN_EQ_VOL_PCT, MAX_EQ_VOL_PCT)
            && in_closed(self.target_ret_pct, MIN_TARGET_RET_PCT, MAX_TARGET_RET_PCT)
    }
}

/// Vector dot product in `f64`.
pub fn dot3(a: Vec3, b: Vec3) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

/// Matrix-vector product `M * v` in `f64`.
pub fn mat_vec3(m: Mat3, v: Vec3) -> Vec3 {
    [dot3(m[0], v), dot3(m[1], v), dot3(m[2], v)]
}

/// Portfolio variance `w^T * Sigma * w` in `f64`.
pub fn quad_form3(w: Vec3, s: Mat3) -> f64 {
    dot3(w, mat_vec3(s, w))
}

/// Construct the explicit 3x3 covariance matrix `Sigma` from volatilities and `corr_sb`.
pub fn build_covariance(vols: Vec3, corr_sb: f64) -> Mat3 {
    let rho: Mat3 = [
        [1.0, corr_sb, RHO_EQ_RA],
        [corr_sb, 1.0, RHO_BD_RA],
        [RHO_EQ_RA, RHO_BD_RA, 1.0],
    ];
    let mut s = [[0.0_f64; 3]; 3];
    for i in 0..3 {
        for j in 0..3 {
            s[i][j] = vols[i] * vols[j] * rho[i][j];
        }
    }
    s
}

/// Sylvester's leading principal minors `(s11, det2, det3)` for a 3x3 matrix.
pub fn sylvester_minors(s: Mat3) -> (f64, f64, f64) {
    let m1 = s[0][0];
    let m2 = s[0][0] * s[1][1] - s[0][1] * s[1][0];
    let c00 = s[1][1] * s[2][2] - s[1][2] * s[2][1];
    let c01 = s[1][0] * s[2][2] - s[1][2] * s[2][0];
    let c02 = s[1][0] * s[2][1] - s[1][1] * s[2][0];
    let m3 = s[0][0] * c00 - s[0][1] * c01 + s[0][2] * c02;
    (m1, m2, m3)
}

/// Closed-form 3x3 inverse via adjugate / determinant, enforcing Sylvester SPD (`det3 > 1e-9`).
pub fn invert_spd_3x3(s: Mat3) -> Result<Mat3, String> {
    let (m1, m2, det) = sylvester_minors(s);
    if !m1.is_finite() || !m2.is_finite() || !det.is_finite() || m1 <= 0.0 || m2 <= 0.0 {
        return Err("covariance matrix Sigma fails Sylvester SPD criterion".into());
    }
    if det <= 1e-9 {
        return Err("covariance determinant det(Sigma) <= 1e-9 (near-singular)".into());
    }
    let inv_d = 1.0 / det;
    Ok([
        [
            (s[1][1] * s[2][2] - s[1][2] * s[2][1]) * inv_d,
            (s[0][2] * s[2][1] - s[0][1] * s[2][2]) * inv_d,
            (s[0][1] * s[1][2] - s[0][2] * s[1][1]) * inv_d,
        ],
        [
            (s[1][2] * s[2][0] - s[1][0] * s[2][2]) * inv_d,
            (s[0][0] * s[2][2] - s[0][2] * s[2][0]) * inv_d,
            (s[0][2] * s[1][0] - s[0][0] * s[1][2]) * inv_d,
        ],
        [
            (s[1][0] * s[2][1] - s[1][1] * s[2][0]) * inv_d,
            (s[0][1] * s[2][0] - s[0][0] * s[2][1]) * inv_d,
            (s[0][0] * s[1][1] - s[0][1] * s[1][0]) * inv_d,
        ],
    ])
}

/// Maximum entrywise residual `max_{i,j} |(A * B)_{ij} - I_{ij}|`.
pub fn inverse_residual(a: Mat3, b: Mat3) -> f64 {
    let mut err = 0.0_f64;
    for (i, row) in a.iter().enumerate() {
        for j in [0, 1, 2] {
            let prod = row[0] * b[0][j] + row[1] * b[1][j] + row[2] * b[2][j];
            let target = if i == j { 1.0 } else { 0.0 };
            err = err.max((prod - target).abs());
        }
    }
    err
}

/// Portfolio weights, expected return, volatility, and Sharpe ratio.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PortfolioPoint {
    pub weights: Vec3,
    pub ret: f64,
    pub vol: f64,
    pub sharpe: f64,
}

/// Complete analytical Merton / Markowitz frontier solution.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FrontierSolution {
    pub sigma: Mat3,
    pub sigma_inv: Mat3,
    pub det: f64,
    pub a: f64,
    pub b: f64,
    pub c: f64,
    pub d: f64,
    pub gmv: PortfolioPoint,
    pub tangency: PortfolioPoint,
    pub target: PortfolioPoint,
    pub rf: f64,
}

impl FrontierSolution {
    /// Minimum-variance frontier portfolio for an arbitrary target return `mu_p`.
    pub fn frontier_portfolio(&self, mu_p: f64) -> PortfolioPoint {
        let ones = [1.0, 1.0, 1.0];
        let inv_ones = mat_vec3(self.sigma_inv, ones);
        let inv_mu = mat_vec3(self.sigma_inv, ASSET_MU);
        let mut w = [0.0_f64; 3];
        for i in 0..3 {
            let g_i = (self.b * inv_ones[i] - self.a * inv_mu[i]) / self.d;
            let h_i = (self.c * inv_mu[i] - self.a * inv_ones[i]) / self.d;
            w[i] = g_i + h_i * mu_p;
        }
        let var = quad_form3(w, self.sigma).max(0.0);
        let vol = var.sqrt();
        let ret = dot3(w, ASSET_MU);
        let sharpe = if vol > 1e-12 {
            (ret - self.rf) / vol
        } else {
            0.0
        };
        PortfolioPoint {
            weights: w,
            ret,
            vol,
            sharpe,
        }
    }

    /// Capital Market Line (Two-Fund Separation) expected return at volatility `sigma_p`.
    pub fn cml_return(&self, sigma_p: f64) -> f64 {
        self.rf + self.tangency.sharpe * sigma_p
    }
}

/// Solve the exact 3-asset Markowitz frontier, GMV, and Tangency portfolio in `f64`.
pub fn solve_markowitz(p: &MarkowitzParams) -> Result<FrontierSolution, String> {
    let sigma = build_covariance(p.asset_vols(), p.corr_sb);
    let (_, _, det) = sylvester_minors(sigma);
    let sigma_inv = invert_spd_3x3(sigma)?;
    let ones = [1.0, 1.0, 1.0];
    let inv_ones = mat_vec3(sigma_inv, ones);
    let inv_mu = mat_vec3(sigma_inv, ASSET_MU);
    let a = dot3(ones, inv_mu);
    let b = dot3(ASSET_MU, inv_mu);
    let c = dot3(ones, inv_ones);
    let d = b * c - a * a;
    let d_ok = d.is_finite() && d > 1e-12;
    check_tol(d_ok, "degenerate frontier discriminant D <= 0")?;

    let rf = p.rf();
    let mu_gmv = a / c;
    check_tol(
        rf < mu_gmv - 1e-6,
        "risk-free rate rf >= mu_gmv (tangency undefined)",
    )?;

    let w_gmv = [inv_ones[0] / c, inv_ones[1] / c, inv_ones[2] / c];
    let vol_gmv = (1.0 / c).sqrt();
    let gmv = PortfolioPoint {
        weights: w_gmv,
        ret: mu_gmv,
        vol: vol_gmv,
        sharpe: (mu_gmv - rf) / vol_gmv,
    };

    let excess = [ASSET_MU[0] - rf, ASSET_MU[1] - rf, ASSET_MU[2] - rf];
    let z = mat_vec3(sigma_inv, excess);
    let z_sum = z[0] + z[1] + z[2];
    let w_tan = [z[0] / z_sum, z[1] / z_sum, z[2] / z_sum];
    let ret_tan = dot3(w_tan, ASSET_MU);
    let vol_tan = quad_form3(w_tan, sigma).sqrt();
    let tangency = PortfolioPoint {
        weights: w_tan,
        ret: ret_tan,
        vol: vol_tan,
        sharpe: (ret_tan - rf) / vol_tan,
    };

    let mut sol = FrontierSolution {
        sigma,
        sigma_inv,
        det,
        a,
        b,
        c,
        d,
        gmv,
        tangency,
        target: gmv,
        rf,
    };
    sol.target = sol.frontier_portfolio(p.target_ret());
    Ok(sol)
}

fn verify_gmv_and_inverse(sol: &FrontierSolution) -> Result<(), String> {
    let inv_err = inverse_residual(sol.sigma, sol.sigma_inv);
    check_tol(inv_err <= 1e-9, "Sigma * Sigma^-1 inverse residual > 1e-9")?;
    let w_sum = sol.gmv.weights[0] + sol.gmv.weights[1] + sol.gmv.weights[2];
    check_tol((w_sum - 1.0).abs() <= 1e-9, "GMV weight sum != 1.0")?;
    let sw = mat_vec3(sol.sigma, sol.gmv.weights);
    let target = 1.0 / sol.c;
    let gmv_err = (sw[0] - target)
        .abs()
        .max((sw[1] - target).abs())
        .max((sw[2] - target).abs());
    check_tol(gmv_err <= 1e-9, "GMV optimality Sigma*w != (1/C)*1")
}

fn verify_tangency_kkt(sol: &FrontierSolution) -> Result<(), String> {
    let w = sol.tangency.weights;
    let sum_ok = (w[0] + w[1] + w[2] - 1.0).abs() <= 1e-9;
    check_tol(sum_ok, "tangency weight sum != 1.0")?;
    let sw = mat_vec3(sol.sigma, w);
    let kkt_const = 1.0 / (sol.a - sol.c * sol.rf);
    for i in 0..3 {
        let ex_i = ASSET_MU[i] - sol.rf;
        let err = if ex_i.abs() > 1e-9 {
            (sw[i] / ex_i - kkt_const).abs()
        } else {
            sw[i].abs()
        };
        check_tol(err <= 1e-9, "tangency KKT optimality violated")?;
    }
    Ok(())
}

fn verify_sharpe_dominance(sol: &FrontierSolution) -> Result<(), String> {
    for k in 0..=20 {
        let mu_test = 0.04 + 0.004 * f64::from(k);
        let pt = sol.frontier_portfolio(mu_test);
        let sharpe_ok = sol.tangency.sharpe >= pt.sharpe - 1e-9;
        check_tol(sharpe_ok, "tangency Sharpe not maximal on frontier")?;
        let cml_ok = sol.cml_return(pt.vol) >= pt.ret - 1e-9;
        check_tol(cml_ok, "CML does not dominate risky frontier")?;
    }
    Ok(())
}

#[repr(usize)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MarkowitzRegime {
    Classic6040NegCorr = 0,
    Inflation2022PosCorr = 1,
    CrisisVolSpike = 2,
    LowRateZlb = 3,
    HighRateRegime = 4,
}

pub const ALL_MARKOWITZ_REGIMES: [MarkowitzRegime; 5] = [
    MarkowitzRegime::Classic6040NegCorr,
    MarkowitzRegime::Inflation2022PosCorr,
    MarkowitzRegime::CrisisVolSpike,
    MarkowitzRegime::LowRateZlb,
    MarkowitzRegime::HighRateRegime,
];

const REGIME_SPECS: [(&str, MarkowitzParams); 5] = [
    (
        "Classic 60/40 Neg-Corr (-0.25)",
        MarkowitzParams {
            rf_pct: 3.0000,
            corr_sb: -0.2500,
            eq_vol_pct: 16.0000,
            target_ret_pct: 8.0000,
        },
    ),
    (
        "2022 Inflation Pos-Corr (+0.55)",
        MarkowitzParams {
            rf_pct: 4.0000,
            corr_sb: 0.5500,
            eq_vol_pct: 20.0000,
            target_ret_pct: 8.5000,
        },
    ),
    (
        "Crisis Vol-Spike (eq_vol=28%)",
        MarkowitzParams {
            rf_pct: 2.0000,
            corr_sb: -0.4000,
            eq_vol_pct: 28.0000,
            target_ret_pct: 7.5000,
        },
    ),
    (
        "Low-Rate ZLB (rf=0.25%)",
        MarkowitzParams {
            rf_pct: 0.2500,
            corr_sb: -0.3000,
            eq_vol_pct: 15.0000,
            target_ret_pct: 7.5000,
        },
    ),
    (
        "High-Rate Regime (rf=5.0%)",
        MarkowitzParams {
            rf_pct: 5.0000,
            corr_sb: 0.2500,
            eq_vol_pct: 16.0000,
            target_ret_pct: 9.0000,
        },
    ),
];

impl MarkowitzRegime {
    pub fn from_index(idx: usize) -> Self {
        ALL_MARKOWITZ_REGIMES[idx % ALL_MARKOWITZ_REGIMES.len()]
    }

    pub const fn index(self) -> usize {
        self as usize
    }

    pub fn label(self) -> &'static str {
        REGIME_SPECS[self as usize].0
    }

    pub fn next(self) -> Self {
        Self::from_index(self.index() + 1)
    }

    pub fn initial_params(self) -> MarkowitzParams {
        REGIME_SPECS[self as usize].1
    }
}

#[derive(Clone, Debug)]
pub struct MarkowitzSim {
    pub params: MarkowitzParams,
    pub regime: MarkowitzRegime,
    pub cursor_ret_pct: f64,
    pub phase_sec: f64,
    pub steps: u64,
}

impl MarkowitzSim {
    pub fn new(regime: MarkowitzRegime) -> Self {
        let params = regime.initial_params();
        Self {
            cursor_ret_pct: params.target_ret_pct,
            params,
            regime,
            phase_sec: 0.0,
            steps: 0,
        }
    }

    pub fn reset(&mut self) {
        let rg = self.regime;
        *self = Self::new(rg);
    }

    pub fn select_regime(&mut self, regime: MarkowitzRegime) {
        self.regime = regime;
        self.reset();
    }

    pub fn cycle_scenario(&mut self) {
        self.regime = self.regime.next();
        self.reset();
    }

    pub fn apply_params(&mut self, params: MarkowitzParams) {
        self.params = params;
        if params.target_ret_pct.is_finite() {
            self.cursor_ret_pct = params
                .target_ret_pct
                .clamp(MIN_TARGET_RET_PCT, MAX_TARGET_RET_PCT);
        }
    }

    pub fn step(&mut self, dt_sec: f64) {
        if !dt_sec.is_finite() || dt_sec <= 0.0 {
            return;
        }
        self.steps = self.steps.saturating_add(1);
        self.phase_sec += dt_sec.min(0.1);
        let sweep = 0.5 + 0.5 * (self.phase_sec * 0.55).sin();
        self.cursor_ret_pct = 6.2 + sweep * 5.2;
    }

    pub fn check_contract(&self) -> Result<FrontierSolution, String> {
        if !self.params.bounds_valid() {
            return Err("rf [0,6], corr_sb [-0.60,0.85], eq_vol [8,30], target_ret [4,12]".into());
        }
        let sol = solve_markowitz(&self.params)?;
        verify_gmv_and_inverse(&sol)?;
        verify_tangency_kkt(&sol)?;
        verify_sharpe_dominance(&sol)?;
        Ok(sol)
    }

    pub fn invariant_ok(&self) -> bool {
        self.check_contract().is_ok()
    }

    pub fn invariant_text(&self) -> String {
        match self.check_contract() {
            Ok(sol) => format!(
                "OK: SPD det>0 | GMV=({}%,{}%) | Tan=({}%,{}%) Sharpe={} | sum(w)=1",
                fmt_fixed2(sol.gmv.vol * 100.0),
                fmt_fixed2(sol.gmv.ret * 100.0),
                fmt_fixed2(sol.tangency.vol * 100.0),
                fmt_fixed2(sol.tangency.ret * 100.0),
                fmt_fixed2(sol.tangency.sharpe),
            ),
            Err(msg) => format!("FALSIFIED: {msg}"),
        }
    }

    pub fn metric_text(&self) -> String {
        match self.check_contract() {
            Ok(sol) => format!(
                "Sharpe*={} | Tan w=[{}%,{}%,{}%] | GMV vol={}% | Target vol={}%",
                fmt_fixed2(sol.tangency.sharpe),
                fmt_fixed2(sol.tangency.weights[0] * 100.0),
                fmt_fixed2(sol.tangency.weights[1] * 100.0),
                fmt_fixed2(sol.tangency.weights[2] * 100.0),
                fmt_fixed2(sol.gmv.vol * 100.0),
                fmt_fixed2(sol.target.vol * 100.0),
            ),
            Err(_) => "F13 MARKOWITZ: out-of-domain or rf >= mu_gmv (use Repair)".into(),
        }
    }
}

fn clamp_or_default(v: f64, lo: f64, hi: f64, fallback: f64) -> f64 {
    quantize_4(if v.is_finite() {
        v.clamp(lo, hi)
    } else {
        fallback
    })
}

/// Project out-of-bounds, NaN/Inf, or `rf >= mu_gmv` parameters back onto the valid SPD domain.
pub fn project_and_recover(p: &mut MarkowitzParams, sim: &mut MarkowitzSim) {
    let d = MarkowitzParams::default();
    p.rf_pct = clamp_or_default(p.rf_pct, MIN_RF_PCT, MAX_RF_PCT, d.rf_pct);
    p.corr_sb = clamp_or_default(p.corr_sb, MIN_CORR_SB, MAX_CORR_SB, d.corr_sb);
    p.eq_vol_pct = clamp_or_default(p.eq_vol_pct, MIN_EQ_VOL_PCT, MAX_EQ_VOL_PCT, d.eq_vol_pct);
    p.target_ret_pct = clamp_or_default(
        p.target_ret_pct,
        MIN_TARGET_RET_PCT,
        MAX_TARGET_RET_PCT,
        d.target_ret_pct,
    );
    let sigma = build_covariance(p.asset_vols(), p.corr_sb);
    let sigma_inv = invert_spd_3x3(sigma).expect("clamped covariance is SPD");
    let ones = [1.0, 1.0, 1.0];
    let a = dot3(ones, mat_vec3(sigma_inv, ASSET_MU));
    let c = dot3(ones, mat_vec3(sigma_inv, ones));
    let mu_gmv_pct = (a / c) * 100.0;
    if p.rf_pct >= mu_gmv_pct - 0.1 {
        p.rf_pct = quantize_4((mu_gmv_pct - 0.5).clamp(MIN_RF_PCT, MAX_RF_PCT));
    }
    sim.apply_params(*p);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spd_inverse_and_all_five_regimes_satisfy_contract() {
        for (idx, &regime) in ALL_MARKOWITZ_REGIMES.iter().enumerate() {
            assert_eq!(MarkowitzRegime::from_index(idx), regime);
            assert_eq!(regime.index(), idx);
            assert!(!regime.label().is_empty());

            let sim = MarkowitzSim::new(regime);
            let sol = sim.check_contract().expect("regime satisfies contract");
            assert!(sol.det > 1e-9);
            assert!(sol.d > 0.0);
            assert!(sol.tangency.sharpe > sol.gmv.sharpe - 1e-9);
            assert!(inverse_residual(sol.sigma, sol.sigma_inv) <= 1e-9);
            assert!(sim.invariant_ok());
            assert!(sim.invariant_text().starts_with("OK:"));
            assert!(sim.metric_text().contains("Sharpe*="));
        }
    }

    #[test]
    fn non_spd_singular_and_rf_above_gmv_falsify_cleanly() {
        let non_spd: Mat3 = [[0.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];
        assert!(invert_spd_3x3(non_spd).is_err());

        let near_singular: Mat3 = [[1.0, 1.0, 0.0], [1.0, 1.0 + 1e-12, 0.0], [0.0, 0.0, 1.0]];
        assert!(invert_spd_3x3(near_singular).is_err());

        // Exercise zero-excess-return branch in KKT check (rf == ASSET_MU[1] == 5.8%):
        let mut sim = MarkowitzSim::new(MarkowitzRegime::Classic6040NegCorr);
        sim.apply_params(MarkowitzParams {
            rf_pct: 5.8,
            corr_sb: -0.25,
            eq_vol_pct: 16.0,
            target_ret_pct: 8.0,
        });
        assert!(sim.invariant_ok());

        // Exercise zero-vol branch in frontier_portfolio via synthetic zero-sigma solution:
        let mut zero_sol = sim.check_contract().expect("valid");
        zero_sol.sigma = [[0.0; 3]; 3];
        let pt_zero = zero_sol.frontier_portfolio(0.08);
        assert_eq!(pt_zero.sharpe, 0.0);

        // Push rf >= mu_gmv (at corr_sb=0.85, eq_vol=8.0, rf=6.0 -> rf >= mu_gmv) -> FALSIFIED:
        sim.apply_params(MarkowitzParams {
            rf_pct: 6.0,
            corr_sb: 0.85,
            eq_vol_pct: 8.0,
            target_ret_pct: 8.0,
        });
        assert!(!sim.invariant_ok());
        assert!(sim.invariant_text().contains("rf >= mu_gmv"));
        assert!(sim.metric_text().contains("use Repair"));

        let mut repaired = sim.params;
        project_and_recover(&mut repaired, &mut sim);
        assert!(repaired.rf_pct < 6.0);
        assert!(sim.invariant_ok());
    }

    #[test]
    fn spec_roundtrip_step_navigation_and_nan_repair_work() {
        let mut sim = MarkowitzSim::new(MarkowitzRegime::Classic6040NegCorr);
        let spec = sim.params.to_spec();
        let parsed = MarkowitzParams::from_spec(&spec).expect("valid spec");
        assert_eq!(parsed, sim.params);
        assert!(MarkowitzParams::from_spec("unknown=1").is_err());

        sim.step(0.0);
        sim.step(f64::NAN);
        assert_eq!(sim.steps, 0);
        sim.step(0.05);
        assert_eq!(sim.steps, 1);

        sim.select_regime(MarkowitzRegime::LowRateZlb);
        assert_eq!(sim.regime, MarkowitzRegime::LowRateZlb);
        sim.cycle_scenario();
        assert_eq!(sim.regime, MarkowitzRegime::HighRateRegime);
        sim.reset();
        assert_eq!(sim.regime, MarkowitzRegime::HighRateRegime);

        let bad_nan_target = MarkowitzParams {
            rf_pct: f64::NAN,
            corr_sb: 0.99,
            eq_vol_pct: 50.0,
            target_ret_pct: f64::NAN,
        };
        sim.apply_params(bad_nan_target);
        assert!(!sim.invariant_ok());
        assert!(sim.cursor_ret_pct.is_finite());

        let bad = MarkowitzParams {
            rf_pct: f64::NAN,
            corr_sb: 0.99,
            eq_vol_pct: 50.0,
            target_ret_pct: 1.0,
        };
        sim.apply_params(bad);
        assert!(!sim.invariant_ok());
        assert!(sim.invariant_text().starts_with("FALSIFIED:"));

        let mut repaired = sim.params;
        project_and_recover(&mut repaired, &mut sim);
        assert_eq!(repaired.rf_pct, 3.0);
        assert_eq!(repaired.corr_sb, MAX_CORR_SB);
        assert_eq!(repaired.eq_vol_pct, MAX_EQ_VOL_PCT);
        assert_eq!(repaired.target_ret_pct, MIN_TARGET_RET_PCT);
        assert!(sim.invariant_ok());
    }
}

#[cfg(test)]
mod bounds_valid_edge_pins {
    use super::*;

    fn valid_base() -> MarkowitzParams {
        let base = MarkowitzParams::default();
        assert!(base.bounds_valid());
        base
    }

    #[test]
    fn rf_bounds_pinned_at_0_and_6() {
        let base = valid_base();
        let rf = |v: f64| MarkowitzParams { rf_pct: v, ..base }.bounds_valid();
        assert!(rf(6.0) && !rf(6.05) && !rf(6.1) && !rf(6.3) && rf(5.9));
        assert!(rf(0.0) && !rf(-0.1) && rf(0.1));
    }

    #[test]
    fn corr_sb_bounds_pinned_at_minus_0_60_and_0_85() {
        let base = valid_base();
        let corr = |v: f64| MarkowitzParams { corr_sb: v, ..base }.bounds_valid();
        assert!(corr(0.85) && !corr(0.855) && !corr(0.86) && !corr(0.90) && corr(0.84));
        assert!(corr(-0.60) && !corr(-0.605) && !corr(-0.61) && !corr(-0.64) && corr(-0.59));
    }

    #[test]
    fn eq_vol_bounds_pinned_at_8_and_30() {
        let base = valid_base();
        let eq = |v: f64| {
            MarkowitzParams {
                eq_vol_pct: v,
                ..base
            }
            .bounds_valid()
        };
        assert!(eq(8.0) && !eq(7.95) && !eq(7.9) && !eq(7.5) && eq(8.1));
        assert!(eq(30.0) && !eq(30.05) && !eq(30.1) && !eq(31.5) && eq(29.9));
    }

    #[test]
    fn target_ret_bounds_pinned_at_4_and_12() {
        let base = valid_base();
        let tgt = |v: f64| {
            MarkowitzParams {
                target_ret_pct: v,
                ..base
            }
            .bounds_valid()
        };
        assert!(tgt(4.0) && !tgt(3.95) && !tgt(3.9) && !tgt(3.8) && tgt(4.1));
        assert!(tgt(12.0) && !tgt(12.05) && !tgt(12.1) && !tgt(12.6) && tgt(11.9));
    }

    #[test]
    fn clamp_or_default_clamps_falls_back_on_nan_and_quantizes_4() {
        assert!((clamp_or_default(5.123_449, 4.0, 12.0, 8.0) - 5.1234).abs() < 1e-9);
        assert!((clamp_or_default(12.6, 4.0, 12.0, 8.0) - 12.0).abs() < 1e-9);
        assert!((clamp_or_default(3.8, 4.0, 12.0, 8.0) - 4.0).abs() < 1e-9);
        assert!((clamp_or_default(f64::NAN, 4.0, 12.0, 8.0) - 8.0).abs() < 1e-9);
    }

    #[test]
    fn clamp_or_default_rounds_to_nearest_4_places_not_floor() {
        assert!((clamp_or_default(5.123_456, 4.0, 12.0, 8.0) - 5.1235).abs() < 1e-9);
    }
}
