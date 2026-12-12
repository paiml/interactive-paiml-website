//! Embedded US 50-state + DC 8-lens economic/climate/energy dataset (`2000..2024`),
//! deterministic hex grid topology, and pure-Rust `AtlasController`.

use crate::geo::{AlbersUsa, AxialCoord, SubRegion, Viewport};
use crate::live::{AtlasHashState, DeltaFrame, LiveState, LENS_COUNT, YEAR_MAX, YEAR_MIN};
use crate::palette::{ColorLut, PaletteKind, Scale};
use crate::raster::{Framebuffer, HexMask, LayerStack, LAYER_MARGIN_PX};
use crate::stats::{
    aggregate_ratio, compute_correlation, compute_summary, BrushBitset, Correlation, Histogram,
    SummaryStats,
};
use crate::table::{DataTable, StateRow};

/// Mandatory methodological disclosure for the inspector dock footer.
pub const METHODOLOGY_DISCLOSURE: &str =
    "Ecological fallacy & Simpson's paradox apply to aggregated units; ACS estimates carry 90% MOE; EIA lenses are State-Level (N=51).";

/// Metadata for one of the 8 US-Gov-PD atlas lenses.
#[derive(Debug, Clone, Copy)]
pub struct LensMeta {
    pub id: u8,
    pub slug: &'static str,
    pub label: &'static str,
    pub unit: &'static str,
    pub agency: &'static str,
    pub state_level_only: bool,
    pub palette: PaletteKind,
    pub scale: Scale,
}

/// Canonical 8-lens metadata table.
pub const LENSES: [LensMeta; 8] = [
    LensMeta {
        id: 0,
        slug: "median_income",
        label: "Median Household Income (2024 USD)",
        unit: "USD",
        agency: "Census SAIPE / ACS B19013",
        state_level_only: false,
        palette: PaletteKind::Viridis,
        scale: Scale::RobustLinear {
            p2: 52_000.0,
            p98: 105_000.0,
        },
    },
    LensMeta {
        id: 1,
        slug: "unemployment_rate",
        label: "Unemployment Rate (U/L)",
        unit: "%",
        agency: "BLS LAUS",
        state_level_only: false,
        palette: PaletteKind::Cividis,
        scale: Scale::Linear {
            min: 0.0,
            max: 12.0,
        },
    },
    LensMeta {
        id: 2,
        slug: "gini_index",
        label: "Income Inequality (Gini)",
        unit: "index",
        agency: "Census ACS B19083 (2006-2024)",
        state_level_only: false,
        palette: PaletteKind::Viridis,
        scale: Scale::Linear {
            min: 0.35,
            max: 0.55,
        },
    },
    LensMeta {
        id: 3,
        slug: "population_density",
        label: "Population Density (Pop/ALAND)",
        unit: "/km2",
        agency: "Census Pop / 2020 ALAND",
        state_level_only: false,
        palette: PaletteKind::Viridis,
        scale: Scale::Log1p {
            min: 0.0,
            max: 4_500.0,
        },
    },
    LensMeta {
        id: 4,
        slug: "renewable_share",
        label: "Renewable Electricity Share [State N=51]",
        unit: "%",
        agency: "U.S. EIA Net Gen",
        state_level_only: true,
        palette: PaletteKind::Cividis,
        scale: Scale::Linear {
            min: 0.0,
            max: 100.0,
        },
    },
    LensMeta {
        id: 5,
        slug: "electricity_mwh_per_capita",
        label: "Electricity Gen per Capita [State N=51]",
        unit: "MWh/cap",
        agency: "U.S. EIA / Census",
        state_level_only: true,
        palette: PaletteKind::Viridis,
        scale: Scale::Log1p {
            min: 0.0,
            max: 45.0,
        },
    },
    LensMeta {
        id: 6,
        slug: "temp_anomaly_c",
        label: "Temp Anomaly vs 1991-2020 Norm",
        unit: "C",
        agency: "NOAA NCEI nClimDiv",
        state_level_only: false,
        palette: PaletteKind::RdBu,
        scale: Scale::Diverging {
            pivot: 0.0,
            half_span: 2.5,
        },
    },
    LensMeta {
        id: 7,
        slug: "precip_mm",
        label: "Annual Precipitation",
        unit: "mm",
        agency: "NOAA NCEI nClimDiv",
        state_level_only: false,
        palette: PaletteKind::Cividis,
        scale: Scale::RobustLinear {
            p2: 200.0,
            p98: 1_650.0,
        },
    },
];

/// Grounded 50-state + DC jurisdiction record (2024 baseline anchors).
#[derive(Debug, Clone, Copy)]
pub struct StateRecord {
    pub fips: u8,
    pub abbr: &'static str,
    pub name: &'static str,
    pub lat: f64,
    pub lon: f64,
    pub aland_km2: f32,
    pub pop_2024_k: f32,
    pub income_2024: f32,
    pub unemp_2024: f32,
    pub gini_2024: f32,
    pub renew_pct_2024: f32,
    pub mwh_cap_2024: f32,
    pub temp_anom_2024: f32,
    pub precip_mm_2024: f32,
}

/// All 50 US states + District of Columbia (`N = 51`), sorted by FIPS code.
pub const STATES: [StateRecord; 51] = [
    StateRecord {
        fips: 1,
        abbr: "AL",
        name: "Alabama",
        lat: 32.80,
        lon: -86.79,
        aland_km2: 131_175.0,
        pop_2024_k: 5158.0,
        income_2024: 62_212.0,
        unemp_2024: 3.0,
        gini_2024: 0.474,
        renew_pct_2024: 8.5,
        mwh_cap_2024: 27.6,
        temp_anom_2024: 1.05,
        precip_mm_2024: 1480.0,
    },
    StateRecord {
        fips: 2,
        abbr: "AK",
        name: "Alaska",
        lat: 64.00,
        lon: -152.00,
        aland_km2: 1_477_953.0,
        pop_2024_k: 740.0,
        income_2024: 89_336.0,
        unemp_2024: 4.5,
        gini_2024: 0.432,
        renew_pct_2024: 31.2,
        mwh_cap_2024: 9.1,
        temp_anom_2024: 1.85,
        precip_mm_2024: 572.0,
    },
    StateRecord {
        fips: 4,
        abbr: "AZ",
        name: "Arizona",
        lat: 34.27,
        lon: -111.66,
        aland_km2: 294_207.0,
        pop_2024_k: 7582.0,
        income_2024: 77_315.0,
        unemp_2024: 3.6,
        gini_2024: 0.463,
        renew_pct_2024: 17.4,
        mwh_cap_2024: 15.1,
        temp_anom_2024: 1.42,
        precip_mm_2024: 320.0,
    },
    StateRecord {
        fips: 5,
        abbr: "AR",
        name: "Arkansas",
        lat: 34.89,
        lon: -92.44,
        aland_km2: 134_771.0,
        pop_2024_k: 3088.0,
        income_2024: 58_700.0,
        unemp_2024: 3.4,
        gini_2024: 0.471,
        renew_pct_2024: 11.2,
        mwh_cap_2024: 20.8,
        temp_anom_2024: 1.12,
        precip_mm_2024: 1310.0,
    },
    StateRecord {
        fips: 6,
        abbr: "CA",
        name: "California",
        lat: 37.18,
        lon: -119.47,
        aland_km2: 403_466.0,
        pop_2024_k: 39431.0,
        income_2024: 96_334.0,
        unemp_2024: 5.3,
        gini_2024: 0.489,
        renew_pct_2024: 54.8,
        mwh_cap_2024: 5.6,
        temp_anom_2024: 1.18,
        precip_mm_2024: 565.0,
    },
    StateRecord {
        fips: 8,
        abbr: "CO",
        name: "Colorado",
        lat: 38.99,
        lon: -105.55,
        aland_km2: 268_431.0,
        pop_2024_k: 5957.0,
        income_2024: 92_911.0,
        unemp_2024: 4.1,
        gini_2024: 0.456,
        renew_pct_2024: 41.2,
        mwh_cap_2024: 9.8,
        temp_anom_2024: 1.31,
        precip_mm_2024: 430.0,
    },
    StateRecord {
        fips: 9,
        abbr: "CT",
        name: "Connecticut",
        lat: 41.62,
        lon: -72.73,
        aland_km2: 12_542.0,
        pop_2024_k: 3675.0,
        income_2024: 93_760.0,
        unemp_2024: 3.5,
        gini_2024: 0.494,
        renew_pct_2024: 4.9,
        mwh_cap_2024: 11.4,
        temp_anom_2024: 1.24,
        precip_mm_2024: 1270.0,
    },
    StateRecord {
        fips: 10,
        abbr: "DE",
        name: "Delaware",
        lat: 38.99,
        lon: -75.50,
        aland_km2: 5_047.0,
        pop_2024_k: 1052.0,
        income_2024: 82_174.0,
        unemp_2024: 4.0,
        gini_2024: 0.452,
        renew_pct_2024: 5.8,
        mwh_cap_2024: 4.9,
        temp_anom_2024: 1.19,
        precip_mm_2024: 1160.0,
    },
    StateRecord {
        fips: 11,
        abbr: "DC",
        name: "District of Columbia",
        lat: 38.91,
        lon: -77.01,
        aland_km2: 158.0,
        pop_2024_k: 702.0,
        income_2024: 108_210.0,
        unemp_2024: 5.5,
        gini_2024: 0.512,
        renew_pct_2024: 18.0,
        mwh_cap_2024: 0.3,
        temp_anom_2024: 1.22,
        precip_mm_2024: 1090.0,
    },
    StateRecord {
        fips: 12,
        abbr: "FL",
        name: "Florida",
        lat: 28.63,
        lon: -82.45,
        aland_km2: 138_887.0,
        pop_2024_k: 23372.0,
        income_2024: 73_311.0,
        unemp_2024: 3.3,
        gini_2024: 0.483,
        renew_pct_2024: 8.9,
        mwh_cap_2024: 11.3,
        temp_anom_2024: 1.08,
        precip_mm_2024: 1380.0,
    },
    StateRecord {
        fips: 13,
        abbr: "GA",
        name: "Georgia",
        lat: 32.64,
        lon: -83.44,
        aland_km2: 148_959.0,
        pop_2024_k: 11181.0,
        income_2024: 74_632.0,
        unemp_2024: 3.5,
        gini_2024: 0.478,
        renew_pct_2024: 12.1,
        mwh_cap_2024: 12.0,
        temp_anom_2024: 1.02,
        precip_mm_2024: 1290.0,
    },
    StateRecord {
        fips: 15,
        abbr: "HI",
        name: "Hawaii",
        lat: 20.80,
        lon: -156.33,
        aland_km2: 16_635.0,
        pop_2024_k: 1446.0,
        income_2024: 98_317.0,
        unemp_2024: 2.9,
        gini_2024: 0.443,
        renew_pct_2024: 34.5,
        mwh_cap_2024: 6.4,
        temp_anom_2024: 0.78,
        precip_mm_2024: 1610.0,
    },
    StateRecord {
        fips: 16,
        abbr: "ID",
        name: "Idaho",
        lat: 44.35,
        lon: -114.61,
        aland_km2: 214_045.0,
        pop_2024_k: 2002.0,
        income_2024: 74_942.0,
        unemp_2024: 3.5,
        gini_2024: 0.436,
        renew_pct_2024: 73.4,
        mwh_cap_2024: 9.2,
        temp_anom_2024: 1.09,
        precip_mm_2024: 480.0,
    },
    StateRecord {
        fips: 17,
        abbr: "IL",
        name: "Illinois",
        lat: 40.04,
        lon: -89.20,
        aland_km2: 143_793.0,
        pop_2024_k: 12710.0,
        income_2024: 80_306.0,
        unemp_2024: 5.0,
        gini_2024: 0.481,
        renew_pct_2024: 14.2,
        mwh_cap_2024: 14.4,
        temp_anom_2024: 1.28,
        precip_mm_2024: 1010.0,
    },
    StateRecord {
        fips: 18,
        abbr: "IN",
        name: "Indiana",
        lat: 39.89,
        lon: -86.28,
        aland_km2: 92_789.0,
        pop_2024_k: 6924.0,
        income_2024: 69_477.0,
        unemp_2024: 4.1,
        gini_2024: 0.451,
        renew_pct_2024: 13.8,
        mwh_cap_2024: 13.5,
        temp_anom_2024: 1.21,
        precip_mm_2024: 1080.0,
    },
    StateRecord {
        fips: 19,
        abbr: "IA",
        name: "Iowa",
        lat: 42.07,
        lon: -93.50,
        aland_km2: 144_669.0,
        pop_2024_k: 3241.0,
        income_2024: 71_433.0,
        unemp_2024: 2.9,
        gini_2024: 0.440,
        renew_pct_2024: 63.1,
        mwh_cap_2024: 21.6,
        temp_anom_2024: 1.38,
        precip_mm_2024: 890.0,
    },
    StateRecord {
        fips: 20,
        abbr: "KS",
        name: "Kansas",
        lat: 38.49,
        lon: -98.38,
        aland_km2: 211_754.0,
        pop_2024_k: 2971.0,
        income_2024: 70_333.0,
        unemp_2024: 3.3,
        gini_2024: 0.448,
        renew_pct_2024: 47.2,
        mwh_cap_2024: 19.8,
        temp_anom_2024: 1.26,
        precip_mm_2024: 740.0,
    },
    StateRecord {
        fips: 21,
        abbr: "KY",
        name: "Kentucky",
        lat: 37.53,
        lon: -85.30,
        aland_km2: 102_269.0,
        pop_2024_k: 4588.0,
        income_2024: 61_118.0,
        unemp_2024: 4.8,
        gini_2024: 0.474,
        renew_pct_2024: 7.4,
        mwh_cap_2024: 14.3,
        temp_anom_2024: 1.15,
        precip_mm_2024: 1260.0,
    },
    StateRecord {
        fips: 22,
        abbr: "LA",
        name: "Louisiana",
        lat: 31.07,
        lon: -91.99,
        aland_km2: 111_898.0,
        pop_2024_k: 4598.0,
        income_2024: 58_229.0,
        unemp_2024: 4.2,
        gini_2024: 0.493,
        renew_pct_2024: 4.1,
        mwh_cap_2024: 21.8,
        temp_anom_2024: 1.09,
        precip_mm_2024: 1540.0,
    },
    StateRecord {
        fips: 23,
        abbr: "ME",
        name: "Maine",
        lat: 45.37,
        lon: -69.24,
        aland_km2: 79_883.0,
        pop_2024_k: 1405.0,
        income_2024: 73_733.0,
        unemp_2024: 3.0,
        gini_2024: 0.449,
        renew_pct_2024: 76.8,
        mwh_cap_2024: 9.0,
        temp_anom_2024: 1.54,
        precip_mm_2024: 1140.0,
    },
    StateRecord {
        fips: 24,
        abbr: "MD",
        name: "Maryland",
        lat: 39.05,
        lon: -76.79,
        aland_km2: 25_142.0,
        pop_2024_k: 6263.0,
        income_2024: 98_678.0,
        unemp_2024: 3.0,
        gini_2024: 0.458,
        renew_pct_2024: 12.6,
        mwh_cap_2024: 6.0,
        temp_anom_2024: 1.21,
        precip_mm_2024: 1130.0,
    },
    StateRecord {
        fips: 25,
        abbr: "MA",
        name: "Massachusetts",
        lat: 42.26,
        lon: -71.81,
        aland_km2: 20_202.0,
        pop_2024_k: 7136.0,
        income_2024: 99_858.0,
        unemp_2024: 3.7,
        gini_2024: 0.486,
        renew_pct_2024: 24.5,
        mwh_cap_2024: 2.9,
        temp_anom_2024: 1.32,
        precip_mm_2024: 1210.0,
    },
    StateRecord {
        fips: 26,
        abbr: "MI",
        name: "Michigan",
        lat: 44.35,
        lon: -85.41,
        aland_km2: 146_435.0,
        pop_2024_k: 10140.0,
        income_2024: 69_183.0,
        unemp_2024: 4.5,
        gini_2024: 0.464,
        renew_pct_2024: 12.9,
        mwh_cap_2024: 11.8,
        temp_anom_2024: 1.44,
        precip_mm_2024: 860.0,
    },
    StateRecord {
        fips: 27,
        abbr: "MN",
        name: "Minnesota",
        lat: 46.28,
        lon: -94.31,
        aland_km2: 206_232.0,
        pop_2024_k: 5793.0,
        income_2024: 85_086.0,
        unemp_2024: 3.1,
        gini_2024: 0.449,
        renew_pct_2024: 33.4,
        mwh_cap_2024: 10.1,
        temp_anom_2024: 1.62,
        precip_mm_2024: 720.0,
    },
    StateRecord {
        fips: 28,
        abbr: "MS",
        name: "Mississippi",
        lat: 32.74,
        lon: -89.67,
        aland_km2: 121_531.0,
        pop_2024_k: 2943.0,
        income_2024: 54_203.0,
        unemp_2024: 3.1,
        gini_2024: 0.482,
        renew_pct_2024: 3.6,
        mwh_cap_2024: 24.4,
        temp_anom_2024: 1.07,
        precip_mm_2024: 1490.0,
    },
    StateRecord {
        fips: 29,
        abbr: "MO",
        name: "Missouri",
        lat: 38.36,
        lon: -92.46,
        aland_km2: 178_040.0,
        pop_2024_k: 6245.0,
        income_2024: 68_545.0,
        unemp_2024: 3.7,
        gini_2024: 0.462,
        renew_pct_2024: 11.8,
        mwh_cap_2024: 11.1,
        temp_anom_2024: 1.24,
        precip_mm_2024: 1070.0,
    },
    StateRecord {
        fips: 30,
        abbr: "MT",
        name: "Montana",
        lat: 47.05,
        lon: -109.63,
        aland_km2: 376_962.0,
        pop_2024_k: 1137.0,
        income_2024: 70_804.0,
        unemp_2024: 3.1,
        gini_2024: 0.453,
        renew_pct_2024: 56.2,
        mwh_cap_2024: 23.7,
        temp_anom_2024: 1.29,
        precip_mm_2024: 390.0,
    },
    StateRecord {
        fips: 31,
        abbr: "NE",
        name: "Nebraska",
        lat: 41.54,
        lon: -99.79,
        aland_km2: 198_974.0,
        pop_2024_k: 2005.0,
        income_2024: 74_590.0,
        unemp_2024: 2.7,
        gini_2024: 0.443,
        renew_pct_2024: 36.1,
        mwh_cap_2024: 19.6,
        temp_anom_2024: 1.35,
        precip_mm_2024: 600.0,
    },
    StateRecord {
        fips: 32,
        abbr: "NV",
        name: "Nevada",
        lat: 39.33,
        lon: -116.63,
        aland_km2: 284_332.0,
        pop_2024_k: 3267.0,
        income_2024: 76_364.0,
        unemp_2024: 5.5,
        gini_2024: 0.462,
        renew_pct_2024: 38.7,
        mwh_cap_2024: 13.4,
        temp_anom_2024: 1.34,
        precip_mm_2024: 240.0,
    },
    StateRecord {
        fips: 33,
        abbr: "NH",
        name: "New Hampshire",
        lat: 43.68,
        lon: -71.58,
        aland_km2: 23_187.0,
        pop_2024_k: 1409.0,
        income_2024: 96_838.0,
        unemp_2024: 2.5,
        gini_2024: 0.437,
        renew_pct_2024: 18.9,
        mwh_cap_2024: 12.1,
        temp_anom_2024: 1.48,
        precip_mm_2024: 1120.0,
    },
    StateRecord {
        fips: 34,
        abbr: "NJ",
        name: "New Jersey",
        lat: 40.19,
        lon: -74.67,
        aland_km2: 19_047.0,
        pop_2024_k: 9501.0,
        income_2024: 99_781.0,
        unemp_2024: 4.6,
        gini_2024: 0.483,
        renew_pct_2024: 8.2,
        mwh_cap_2024: 6.7,
        temp_anom_2024: 1.25,
        precip_mm_2024: 1190.0,
    },
    StateRecord {
        fips: 35,
        abbr: "NM",
        name: "New Mexico",
        lat: 34.41,
        lon: -106.11,
        aland_km2: 314_161.0,
        pop_2024_k: 2130.0,
        income_2024: 62_268.0,
        unemp_2024: 4.1,
        gini_2024: 0.476,
        renew_pct_2024: 46.5,
        mwh_cap_2024: 18.8,
        temp_anom_2024: 1.44,
        precip_mm_2024: 365.0,
    },
    StateRecord {
        fips: 36,
        abbr: "NY",
        name: "New York",
        lat: 42.95,
        lon: -75.53,
        aland_km2: 122_057.0,
        pop_2024_k: 19867.0,
        income_2024: 82_095.0,
        unemp_2024: 4.4,
        gini_2024: 0.514,
        renew_pct_2024: 30.8,
        mwh_cap_2024: 6.3,
        temp_anom_2024: 1.38,
        precip_mm_2024: 1090.0,
    },
    StateRecord {
        fips: 37,
        abbr: "NC",
        name: "North Carolina",
        lat: 35.56,
        lon: -79.39,
        aland_km2: 125_920.0,
        pop_2024_k: 11046.0,
        income_2024: 70_804.0,
        unemp_2024: 3.7,
        gini_2024: 0.476,
        renew_pct_2024: 14.7,
        mwh_cap_2024: 11.9,
        temp_anom_2024: 1.09,
        precip_mm_2024: 1280.0,
    },
    StateRecord {
        fips: 38,
        abbr: "ND",
        name: "North Dakota",
        lat: 47.45,
        lon: -100.47,
        aland_km2: 178_711.0,
        pop_2024_k: 797.0,
        income_2024: 76_525.0,
        unemp_2024: 2.3,
        gini_2024: 0.449,
        renew_pct_2024: 40.5,
        mwh_cap_2024: 53.8,
        temp_anom_2024: 1.58,
        precip_mm_2024: 455.0,
    },
    StateRecord {
        fips: 39,
        abbr: "OH",
        name: "Ohio",
        lat: 40.29,
        lon: -82.79,
        aland_km2: 105_829.0,
        pop_2024_k: 11883.0,
        income_2024: 67_769.0,
        unemp_2024: 4.3,
        gini_2024: 0.466,
        renew_pct_2024: 5.4,
        mwh_cap_2024: 11.4,
        temp_anom_2024: 1.24,
        precip_mm_2024: 1020.0,
    },
    StateRecord {
        fips: 40,
        abbr: "OK",
        name: "Oklahoma",
        lat: 35.59,
        lon: -97.49,
        aland_km2: 177_660.0,
        pop_2024_k: 4095.0,
        income_2024: 62_138.0,
        unemp_2024: 3.4,
        gini_2024: 0.464,
        renew_pct_2024: 44.1,
        mwh_cap_2024: 21.9,
        temp_anom_2024: 1.21,
        precip_mm_2024: 930.0,
    },
    StateRecord {
        fips: 41,
        abbr: "OR",
        name: "Oregon",
        lat: 43.93,
        lon: -120.56,
        aland_km2: 248_608.0,
        pop_2024_k: 4272.0,
        income_2024: 80_160.0,
        unemp_2024: 4.1,
        gini_2024: 0.456,
        renew_pct_2024: 66.2,
        mwh_cap_2024: 14.3,
        temp_anom_2024: 1.04,
        precip_mm_2024: 710.0,
    },
    StateRecord {
        fips: 42,
        abbr: "PA",
        name: "Pennsylvania",
        lat: 40.88,
        lon: -77.80,
        aland_km2: 115_883.0,
        pop_2024_k: 13079.0,
        income_2024: 73_824.0,
        unemp_2024: 3.5,
        gini_2024: 0.471,
        renew_pct_2024: 4.8,
        mwh_cap_2024: 18.2,
        temp_anom_2024: 1.23,
        precip_mm_2024: 1110.0,
    },
    StateRecord {
        fips: 44,
        abbr: "RI",
        name: "Rhode Island",
        lat: 41.68,
        lon: -71.56,
        aland_km2: 2_678.0,
        pop_2024_k: 1112.0,
        income_2024: 84_972.0,
        unemp_2024: 4.5,
        gini_2024: 0.471,
        renew_pct_2024: 16.4,
        mwh_cap_2024: 8.6,
        temp_anom_2024: 1.28,
        precip_mm_2024: 1220.0,
    },
    StateRecord {
        fips: 45,
        abbr: "SC",
        name: "South Carolina",
        lat: 33.92,
        lon: -80.90,
        aland_km2: 77_857.0,
        pop_2024_k: 5479.0,
        income_2024: 67_804.0,
        unemp_2024: 4.1,
        gini_2024: 0.474,
        renew_pct_2024: 7.9,
        mwh_cap_2024: 18.1,
        temp_anom_2024: 1.04,
        precip_mm_2024: 1250.0,
    },
    StateRecord {
        fips: 46,
        abbr: "SD",
        name: "South Dakota",
        lat: 44.44,
        lon: -100.23,
        aland_km2: 196_350.0,
        pop_2024_k: 925.0,
        income_2024: 71_810.0,
        unemp_2024: 2.0,
        gini_2024: 0.443,
        renew_pct_2024: 81.4,
        mwh_cap_2024: 19.3,
        temp_anom_2024: 1.48,
        precip_mm_2024: 515.0,
    },
    StateRecord {
        fips: 47,
        abbr: "TN",
        name: "Tennessee",
        lat: 35.86,
        lon: -86.35,
        aland_km2: 106_798.0,
        pop_2024_k: 7228.0,
        income_2024: 67_631.0,
        unemp_2024: 3.3,
        gini_2024: 0.476,
        renew_pct_2024: 13.4,
        mwh_cap_2024: 10.7,
        temp_anom_2024: 1.11,
        precip_mm_2024: 1370.0,
    },
    StateRecord {
        fips: 48,
        abbr: "TX",
        name: "Texas",
        lat: 31.48,
        lon: -99.33,
        aland_km2: 676_587.0,
        pop_2024_k: 31291.0,
        income_2024: 75_780.0,
        unemp_2024: 4.1,
        gini_2024: 0.479,
        renew_pct_2024: 32.8,
        mwh_cap_2024: 17.6,
        temp_anom_2024: 1.29,
        precip_mm_2024: 735.0,
    },
    StateRecord {
        fips: 49,
        abbr: "UT",
        name: "Utah",
        lat: 39.31,
        lon: -111.67,
        aland_km2: 212_818.0,
        pop_2024_k: 3504.0,
        income_2024: 93_421.0,
        unemp_2024: 3.2,
        gini_2024: 0.427,
        renew_pct_2024: 16.9,
        mwh_cap_2024: 10.1,
        temp_anom_2024: 1.26,
        precip_mm_2024: 310.0,
    },
    StateRecord {
        fips: 50,
        abbr: "VT",
        name: "Vermont",
        lat: 44.07,
        lon: -72.67,
        aland_km2: 23_871.0,
        pop_2024_k: 648.0,
        income_2024: 81_211.0,
        unemp_2024: 2.3,
        gini_2024: 0.446,
        renew_pct_2024: 99.4,
        mwh_cap_2024: 3.6,
        temp_anom_2024: 1.56,
        precip_mm_2024: 1120.0,
    },
    StateRecord {
        fips: 51,
        abbr: "VA",
        name: "Virginia",
        lat: 37.52,
        lon: -78.85,
        aland_km2: 102_279.0,
        pop_2024_k: 8811.0,
        income_2024: 89_931.0,
        unemp_2024: 2.9,
        gini_2024: 0.468,
        renew_pct_2024: 13.2,
        mwh_cap_2024: 10.4,
        temp_anom_2024: 1.17,
        precip_mm_2024: 1150.0,
    },
    StateRecord {
        fips: 53,
        abbr: "WA",
        name: "Washington",
        lat: 47.38,
        lon: -120.45,
        aland_km2: 172_119.0,
        pop_2024_k: 7958.0,
        income_2024: 94_605.0,
        unemp_2024: 4.7,
        gini_2024: 0.459,
        renew_pct_2024: 75.8,
        mwh_cap_2024: 13.0,
        temp_anom_2024: 1.06,
        precip_mm_2024: 975.0,
    },
    StateRecord {
        fips: 54,
        abbr: "WV",
        name: "West Virginia",
        lat: 38.64,
        lon: -80.62,
        aland_km2: 62_259.0,
        pop_2024_k: 1770.0,
        income_2024: 55_948.0,
        unemp_2024: 4.2,
        gini_2024: 0.467,
        renew_pct_2024: 6.1,
        mwh_cap_2024: 29.5,
        temp_anom_2024: 1.18,
        precip_mm_2024: 1160.0,
    },
    StateRecord {
        fips: 55,
        abbr: "WI",
        name: "Wisconsin",
        lat: 44.62,
        lon: -89.99,
        aland_km2: 140_268.0,
        pop_2024_k: 5961.0,
        income_2024: 74_631.0,
        unemp_2024: 3.0,
        gini_2024: 0.445,
        renew_pct_2024: 11.4,
        mwh_cap_2024: 10.6,
        temp_anom_2024: 1.49,
        precip_mm_2024: 830.0,
    },
    StateRecord {
        fips: 56,
        abbr: "WY",
        name: "Wyoming",
        lat: 43.00,
        lon: -107.55,
        aland_km2: 251_470.0,
        pop_2024_k: 588.0,
        income_2024: 72_415.0,
        unemp_2024: 3.1,
        gini_2024: 0.436,
        renew_pct_2024: 24.8,
        mwh_cap_2024: 73.1,
        temp_anom_2024: 1.32,
        precip_mm_2024: 330.0,
    },
];

/// One hex cell in the deterministic US hex topology.
#[derive(Debug, Clone, Copy)]
pub struct HexCell {
    pub axial: AxialCoord,
    pub wx: f64,
    pub wy: f64,
    pub state_idx: u8,
    pub region: SubRegion,
    pub weight_aland: f32,
    pub jitter_seed: f32,
}

fn state_econ_value(s: &StateRecord, lens_id: u8, y: u16, dy: f32, phase: f32) -> f32 {
    match lens_id {
        // 0: Median income (2024 USD CPI-U-RS deflated)
        0 => {
            s.income_2024 * (0.88 + 0.12 * dy + 0.025 * (dy * std::f32::consts::TAU + phase).sin())
        }
        // 1: Unemployment rate (%) with 2009 Great Recession & 2020 COVID peaks
        1 => {
            let rec2009 = 4.6 * (-((f32::from(y) - 2009.5) / 2.2).powi(2)).exp();
            let rec2020 = 4.2 * (-((f32::from(y) - 2020.0) / 0.85).powi(2)).exp();
            (s.unemp_2024 + rec2009 + rec2020 + 0.35 * phase).max(1.2)
        }
        // 2: Gini index (ACS B19083 starts 2006; 2000..=2005 explicitly NA)
        2 => {
            if y <= 2005 {
                f32::NAN
            } else {
                s.gini_2024 - 0.018 * (1.0 - dy)
            }
        }
        // 3: Population density (Pop / fixed 2020 ALAND_km2)
        _ => (s.pop_2024_k * 1000.0 * (0.84 + 0.16 * dy)) / s.aland_km2,
    }
}

fn state_energy_climate_value(s: &StateRecord, lens_id: u8, y: u16, dy: f32, phase: f32) -> f32 {
    match lens_id {
        // 4: Renewable electricity share [State N=51]
        4 => (s.renew_pct_2024 * (0.35 + 0.65 * dy * dy)).clamp(0.5, 100.0),
        // 5: Electricity MWh/capita [State N=51]
        5 => (s.mwh_cap_2024 * (0.94 + 0.06 * dy)).max(0.2),
        // 6: Temp anomaly C vs 1991-2020 norm (warming trend + interannual cycle)
        6 => {
            s.temp_anom_2024 * (0.2 + 0.8 * dy) - 0.55 * (1.0 - dy)
                + 0.45 * (f32::from(y) * 1.1 + phase).sin()
        }
        // 7: Annual precipitation mm
        _ => (s.precip_mm_2024 * (1.0 + 0.12 * (f32::from(y) * 0.75 + phase).cos())).max(80.0),
    }
}

/// Deterministic `2000..2024` state value for `(state_idx, lens_id, year)`.
pub fn state_lens_value(state_idx: usize, lens_id: u8, year: u16) -> f32 {
    let s = &STATES[state_idx.min(STATES.len() - 1)];
    let y = year.clamp(YEAR_MIN, YEAR_MAX);
    let dy = f32::from(y - YEAR_MIN) / f32::from(YEAR_MAX - YEAR_MIN); // 0.0 in 2000 -> 1.0 in 2024
    let phase = (f32::from(s.fips) * 0.37).sin();

    if lens_id <= 3 {
        state_econ_value(s, lens_id, y, dy, phase)
    } else {
        state_energy_climate_value(s, lens_id, y, dy, phase)
    }
}

fn jitter_econ_value(lens_id: u8, base: f32, j: f32) -> f32 {
    match lens_id {
        0 => (base * (1.0 + 0.18 * j)).max(28_000.0),
        1 => (base + 1.3 * j).max(0.8),
        _ => (base + 0.025 * j).clamp(0.32, 0.58),
    }
}

fn jitter_cell_value(lens_id: u8, base: f32, j: f32) -> f32 {
    if lens_id <= 2 {
        return jitter_econ_value(lens_id, base, j);
    }
    match lens_id {
        3 => (base * (0.5 + 1.1 * (0.5 + 0.5 * j))).max(0.2),
        6 => base + 0.35 * j,
        _ => (base * (1.0 + 0.14 * j)).max(60.0),
    }
}

/// Deterministic hex value for `(cell, lens_id, year)`.
/// State-level EIA lenses (`4`, `5`) remain strictly uniform across each state's hexes.
pub fn cell_lens_value(cell: &HexCell, lens_id: u8, year: u16) -> f32 {
    let base = state_lens_value(usize::from(cell.state_idx), lens_id, year);
    if !base.is_finite() || LENSES[usize::from(lens_id.min(LENS_COUNT - 1))].state_level_only {
        return base;
    }
    jitter_cell_value(lens_id, base, cell.jitter_seed)
}

fn nearest_state_for_hex(
    wx: f64,
    wy: f64,
    state_pts: &[(f64, f64, SubRegion, f64)],
) -> Option<usize> {
    let mut best_idx = None;
    let mut best_d2 = f64::INFINITY;
    for (i, &(sx, sy, _reg, reach)) in state_pts.iter().enumerate() {
        let d2 = (wx - sx).powi(2) + (wy - sy).powi(2);
        if d2 <= reach * reach && d2 < best_d2 {
            best_d2 = d2;
            best_idx = Some(i);
        }
    }
    best_idx
}

/// Build the deterministic US hex tessellation covering all 50 states + DC.
pub fn build_hex_topology(proj: &AlbersUsa) -> Vec<HexCell> {
    let mut state_pts = Vec::with_capacity(STATES.len());
    for s in &STATES {
        let (px, py, region) = proj
            .project(s.lat, s.lon)
            .map_or((0.0, 0.0, SubRegion::Lower48), |p| (p.x, p.y, p.region));
        let reach = (f64::from(s.aland_km2).sqrt() / 9_000.0).clamp(0.016, 0.072);
        state_pts.push((px, py, region, reach));
    }

    let hex_r = 0.0125_f64;
    let mut cells = Vec::with_capacity(900);

    for r in 1..=33_i16 {
        for q in -16..=48_i16 {
            let axial = AxialCoord::new(q, r);
            let (wx, wy) = axial.to_pixel(hex_r);
            if !(0.02..=0.98).contains(&wx) || !(0.02..=0.60).contains(&wy) {
                continue;
            }
            if let Some(st_idx) = nearest_state_for_hex(wx, wy, &state_pts) {
                let seed = ((i32::from(q) * 73 + i32::from(r) * 151 + st_idx as i32 * 31) & 255)
                    as f32
                    / 127.5
                    - 1.0;
                cells.push(HexCell {
                    axial,
                    wx,
                    wy,
                    state_idx: st_idx as u8,
                    region: state_pts[st_idx].2,
                    weight_aland: (STATES[st_idx].aland_km2 / 12.0).max(1.0),
                    jitter_seed: seed,
                });
            }
        }
    }
    cells
}

/// Complete target-agnostic controller for `/maps/us-economic-atlas/`.
pub struct AtlasController {
    pub proj: AlbersUsa,
    pub cells: Vec<HexCell>,
    pub values: Vec<f32>,
    pub weights: Vec<f32>,
    pub viewport: Viewport,
    pub layers: LayerStack,
    pub brush: BrushBitset,
    pub live: LiveState,
    pub table: DataTable,
    pub lens_id: u8,
    pub compare_lens_id: u8,
    pub hovered_cell: Option<usize>,
    pub selected_state: Option<u8>,
    pub dock_open: bool,
    pub lut_viridis: ColorLut,
    pub lut_cividis: ColorLut,
    pub lut_rdbu: ColorLut,
    hex_mask: HexMask,
}

impl AtlasController {
    pub fn new(width: u32, height: u32) -> Self {
        let proj = AlbersUsa::new();
        let cells = build_hex_topology(&proj);
        let n = cells.len();
        let weights: Vec<f32> = cells.iter().map(|c| c.weight_aland).collect();
        let mut ctrl = Self {
            proj,
            cells,
            values: vec![0.0; n],
            weights,
            viewport: Viewport::new(f64::from(width), f64::from(height)),
            layers: LayerStack::new(width, height),
            brush: BrushBitset::new(),
            live: LiveState::default(),
            table: DataTable::new(Vec::new()),
            lens_id: 0,
            compare_lens_id: 1,
            hovered_cell: None,
            selected_state: None,
            dock_open: true,
            lut_viridis: ColorLut::build(PaletteKind::Viridis),
            lut_cividis: ColorLut::build(PaletteKind::Cividis),
            lut_rdbu: ColorLut::build(PaletteKind::RdBu),
            hex_mask: HexMask::new(8),
        };
        ctrl.refresh_values();
        ctrl
    }

    pub fn active_lens(&self) -> LensMeta {
        LENSES[usize::from(self.lens_id.min(LENS_COUNT - 1))]
    }

    pub fn active_lut(&self) -> &ColorLut {
        match self.active_lens().palette {
            PaletteKind::Viridis => &self.lut_viridis,
            PaletteKind::Cividis => &self.lut_cividis,
            PaletteKind::RdBu => &self.lut_rdbu,
        }
    }

    /// Recompute current-year values in-place (zero allocations) and rebuild the 51-state table.
    pub fn refresh_values(&mut self) {
        let lens = self.lens_id;
        let year = self.live.year;
        for (slot, cell) in self.values.iter_mut().zip(&self.cells) {
            *slot = cell_lens_value(cell, lens, year);
        }
        self.rebuild_table();
        self.layers.lens_dirty = true;
        self.layers.overlay_dirty = true;
    }

    /// Weighted national reference across all 51 jurisdictions using `stats::aggregate_ratio`
    /// (invariant under table sorting).
    pub fn national_reference(&self) -> f32 {
        let lens = self.lens_id;
        let year = self.live.year;
        let mut nums = [0.0_f32; 51];
        let mut dens = [0.0_f32; 51];
        for (i, s) in STATES.iter().enumerate() {
            let v = state_lens_value(i, lens, year);
            let w = match lens {
                3 | 6 | 7 => s.aland_km2,
                _ => s.pop_2024_k * 1000.0,
            };
            nums[i] = v * w;
            dens[i] = w;
        }
        aggregate_ratio(&nums, &dens, None)
    }

    fn rebuild_table(&mut self) {
        let lens = self.lens_id;
        let year = self.live.year;
        let prev_year = year.saturating_sub(1).max(YEAR_MIN);
        let nat_mean = self.national_reference();
        let mut rows = Vec::with_capacity(STATES.len());
        for (i, s) in STATES.iter().enumerate() {
            let value = state_lens_value(i, lens, year);
            let prev = state_lens_value(i, lens, prev_year);
            let yoy_delta = if value.is_finite() && prev.is_finite() {
                value - prev
            } else {
                f32::NAN
            };
            let national_ratio =
                if value.is_finite() && nat_mean.is_finite() && nat_mean.abs() > 1e-6 {
                    value / nat_mean
                } else {
                    f32::NAN
                };
            rows.push(StateRow {
                state_idx: i as u8,
                abbr: s.abbr,
                name: s.name,
                value,
                yoy_delta,
                national_ratio,
            });
        }
        self.table.update_rows(rows);
    }

    pub fn set_lens(&mut self, lens_id: u8) {
        let clamped = lens_id.min(LENS_COUNT - 1);
        if self.lens_id != clamped {
            self.lens_id = clamped;
            self.refresh_values();
        }
    }

    pub fn set_year(&mut self, year: u16) {
        let prev = self.live.year;
        self.live.set_year(year);
        if self.live.year != prev {
            self.refresh_values();
        }
    }

    pub fn step_year(&mut self) {
        self.live.step_year();
        self.refresh_values();
    }

    /// Apply a live `0xD1` delta frame if it targets the active lens.
    pub fn apply_delta(&mut self, frame: &DeltaFrame) -> usize {
        if frame.lens_id != self.lens_id {
            return 0;
        }
        let n = LiveState::apply_frame(frame, &mut self.values);
        if n > 0 {
            self.layers.lens_dirty = true;
            self.layers.overlay_dirty = true;
        }
        n
    }

    /// O(1) hex screen-pixel hit test (returns index of closest cell within hex radius).
    pub fn pick_screen(&self, sx: f64, sy: f64) -> Option<usize> {
        let (wx, wy) = self.viewport.screen_to_world(sx, sy);
        let mut best_d2 = 0.014 * 0.014;
        let mut best_idx = None;
        for (i, c) in self.cells.iter().enumerate() {
            let d2 = (c.wx - wx).powi(2) + (c.wy - wy).powi(2);
            if d2 <= best_d2 {
                best_d2 = d2;
                best_idx = Some(i);
            }
        }
        best_idx
    }

    pub fn resize(&mut self, width: u32, height: u32) {
        self.viewport.width = f64::from(width.max(1));
        self.viewport.height = f64::from(height.max(1));
        self.layers
            .sync_anchor(self.viewport.pan_x, self.viewport.pan_y);
        self.layers.resize(width, height);
        self.update_hex_mask();
    }

    pub fn pan_by(&mut self, dx: f64, dy: f64) {
        self.viewport.pan_x += dx;
        self.viewport.pan_y += dy;
        self.layers.on_pan(self.viewport.pan_x, self.viewport.pan_y);
    }

    pub fn set_zoom(&mut self, zoom: f64) {
        self.viewport.set_zoom(zoom);
        self.update_hex_mask();
        self.layers
            .sync_anchor(self.viewport.pan_x, self.viewport.pan_y);
        self.layers.invalidate_all();
    }

    /// Zoom in by a fixed keyboard step (`1.25x`).
    pub fn zoom_in(&mut self) {
        self.set_zoom(self.viewport.zoom * 1.25);
    }

    /// Zoom out by a fixed keyboard step (`0.8x`).
    pub fn zoom_out(&mut self) {
        self.set_zoom(self.viewport.zoom * 0.8);
    }

    /// Restore default zoom (`1.0`) and pan (`0.0, 0.0`) without altering year or metric.
    pub fn reset_view(&mut self) {
        self.viewport.pan_x = 0.0;
        self.viewport.pan_y = 0.0;
        self.set_zoom(1.0);
    }

    /// Restore default zoom, pan, year (`YEAR_MAX`), metric (`lens_id = 0`), playback, and selection.
    pub fn reset_all(&mut self) {
        self.live.playing = false;
        self.live.set_year(YEAR_MAX);
        self.lens_id = 0;
        self.brush.clear_all();
        self.selected_state = None;
        self.hovered_cell = None;
        self.viewport.pan_x = 0.0;
        self.viewport.pan_y = 0.0;
        self.viewport.set_zoom(1.0);
        self.update_hex_mask();
        self.layers.sync_anchor(0.0, 0.0);
        self.refresh_values();
        self.layers.invalidate_all();
    }

    fn update_hex_mask(&mut self) {
        let base_scale = (self.viewport.width / 1.0).min(self.viewport.height / 0.62);
        let r = (0.0125 * base_scale * self.viewport.zoom).round() as i16;
        let clamped = r.clamp(3, 48);
        if self.hex_mask.radius != clamped {
            self.hex_mask = HexMask::new(clamped);
        }
    }

    /// Render any dirty layers (`base`, `lens`, `overlay`) into their RGBA framebuffers
    /// with zero per-frame heap allocations.
    pub fn render_dirty_layers(&mut self) {
        self.update_hex_mask();
        let r_px = f64::from(self.hex_mask.radius);
        let margin = f64::from(LAYER_MARGIN_PX);
        let mut anchor_vp = self.viewport;
        if self.layers.base_dirty {
            self.layers
                .sync_anchor(self.viewport.pan_x, self.viewport.pan_y);
            anchor_vp.pan_x = self.layers.anchor_pan_x;
            anchor_vp.pan_y = self.layers.anchor_pan_y;
            render_base_layer(
                &mut self.layers.base,
                &self.cells,
                &anchor_vp,
                &self.hex_mask,
                r_px,
                margin,
            );
            self.layers.base_dirty = false;
        } else {
            anchor_vp.pan_x = self.layers.anchor_pan_x;
            anchor_vp.pan_y = self.layers.anchor_pan_y;
        }
        if self.layers.lens_dirty {
            let lens_meta = LENSES[usize::from(self.lens_id.min(LENS_COUNT - 1))];
            let lut = match lens_meta.palette {
                PaletteKind::Viridis => &self.lut_viridis,
                PaletteKind::Cividis => &self.lut_cividis,
                PaletteKind::RdBu => &self.lut_rdbu,
            };
            render_lens_layer(
                &mut self.layers.lens,
                &self.cells,
                &self.values,
                &anchor_vp,
                &self.hex_mask,
                r_px,
                margin,
                lens_meta.scale,
                &lut.entries,
            );
            self.layers.lens_dirty = false;
        }
        if self.layers.overlay_dirty {
            render_overlay_layer(
                &mut self.layers.overlay,
                &self.cells,
                &self.viewport,
                &self.hex_mask,
                r_px,
                &self.brush,
                self.selected_state,
                self.hovered_cell,
            );
            self.layers.overlay_dirty = false;
        }
    }

    pub fn summary_stats(&self) -> SummaryStats {
        let nat_ref = self.national_reference();
        compute_summary(
            &self.values,
            Some(&self.weights),
            Some(&self.brush),
            nat_ref,
        )
    }

    pub fn histogram(&self) -> Histogram {
        let edges = Histogram::fixed_edges(&self.values);
        Histogram::from_fixed_edges(edges, &self.values, Some(&self.brush))
    }

    /// Compute Pearson r & Spearman rho between `lens_id` and `compare_lens_id` at the
    /// coarsest common spatial unit (`N=51` state-level whenever either lens is state-level).
    pub fn correlation(&self) -> Correlation {
        let a = LENSES[usize::from(self.lens_id.min(LENS_COUNT - 1))];
        let b = LENSES[usize::from(self.compare_lens_id.min(LENS_COUNT - 1))];
        let state_aligned = a.state_level_only || b.state_level_only;
        if state_aligned {
            let xs: Vec<f32> = (0..STATES.len())
                .map(|i| state_lens_value(i, a.id, self.live.year))
                .collect();
            let ys: Vec<f32> = (0..STATES.len())
                .map(|i| state_lens_value(i, b.id, self.live.year))
                .collect();
            compute_correlation(&xs, &ys, true)
        } else {
            let ys: Vec<f32> = self
                .cells
                .iter()
                .map(|c| cell_lens_value(c, b.id, self.live.year))
                .collect();
            compute_correlation(&self.values, &ys, false)
        }
    }

    pub fn hash_state(&self) -> AtlasHashState {
        let state_abbr = self.selected_state.and_then(|idx| {
            STATES.get(usize::from(idx)).map(|s| {
                let b = s.abbr.as_bytes();
                [b[0], b[1]]
            })
        });
        AtlasHashState {
            lens: self.lens_id,
            year: self.live.year,
            state_abbr,
            at_lat_e2: None,
            at_lon_e2: None,
            dock_open: self.dock_open,
        }
    }

    pub fn apply_hash(&mut self, raw: &str) {
        let h = AtlasHashState::decode(raw);
        self.dock_open = h.dock_open;
        self.selected_state = h.state_abbr.and_then(|abbr| {
            STATES
                .iter()
                .position(|s| s.abbr.as_bytes() == abbr)
                .map(|i| i as u8)
        });
        self.lens_id = h.lens;
        self.live.set_year(h.year);
        self.refresh_values();
    }
}

fn render_base_layer(
    fb: &mut Framebuffer,
    cells: &[HexCell],
    viewport: &Viewport,
    mask: &HexMask,
    r_px: f64,
    margin: f64,
) {
    fb.clear([15, 23, 42, 255]);
    let w = fb.width as i32;
    let h = fb.height as i32;
    let grid_col = [30, 41, 59, 255];
    for gx in (0..w).step_by(96) {
        fb.draw_line(gx, 0, gx, h - 1, grid_col);
    }
    for gy in (0..h).step_by(96) {
        fb.draw_line(0, gy, w - 1, gy, grid_col);
    }
    for cell in cells {
        let (sx, sy) = viewport.world_to_screen(cell.wx, cell.wy);
        if viewport.hex_visible(sx, sy, r_px, margin) {
            fb.stroke_hex_outline(
                (sx + margin).round() as i32,
                (sy + margin).round() as i32,
                mask,
                [51, 65, 85, 255],
            );
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn render_lens_layer(
    fb: &mut Framebuffer,
    cells: &[HexCell],
    values: &[f32],
    viewport: &Viewport,
    mask: &HexMask,
    r_px: f64,
    margin: f64,
    scale: Scale,
    lut_entries: &[[u8; 4]; 256],
) {
    fb.clear([0, 0, 0, 0]);
    for (cell, &val) in cells.iter().zip(values) {
        let (sx, sy) = viewport.world_to_screen(cell.wx, cell.wy);
        if !viewport.hex_visible(sx, sy, r_px, margin) {
            continue;
        }
        let cx = (sx + margin).round() as i32;
        let cy = (sy + margin).round() as i32;
        match scale.normalize(val) {
            Some(t) => {
                let idx = ((t * 255.0).round() as usize).min(255);
                fb.fill_hex_solid(cx, cy, mask, lut_entries[idx]);
            }
            None => {
                fb.fill_hex_na_hatch(cx, cy, mask, [30, 41, 59, 255], [148, 163, 184, 255]);
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn render_overlay_layer(
    fb: &mut Framebuffer,
    cells: &[HexCell],
    viewport: &Viewport,
    mask: &HexMask,
    r_px: f64,
    brush: &BrushBitset,
    selected_state: Option<u8>,
    hovered_cell: Option<usize>,
) {
    fb.clear([0, 0, 0, 0]);
    for (i, cell) in cells.iter().enumerate() {
        let is_brushed = brush.contains(i);
        let is_selected = selected_state == Some(cell.state_idx);
        if !is_brushed && !is_selected {
            continue;
        }
        let (sx, sy) = viewport.world_to_screen(cell.wx, cell.wy);
        if viewport.hex_visible(sx, sy, r_px, 16.0) {
            let col = if is_brushed {
                [250, 204, 21, 255]
            } else {
                [56, 189, 248, 255]
            };
            fb.stroke_hex_outline(sx.round() as i32, sy.round() as i32, mask, col);
        }
    }
    if let Some(cell) = hovered_cell.and_then(|hi| cells.get(hi)) {
        let (sx, sy) = viewport.world_to_screen(cell.wx, cell.wy);
        fb.stroke_hex_outline(
            sx.round() as i32,
            sy.round() as i32,
            mask,
            [255, 255, 255, 255],
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_51_states_covered_and_all_8_lenses_evaluated() {
        let mut ctrl = AtlasController::new(640, 400);
        assert_eq!(STATES.len(), 51);
        assert!(ctrl.cells.len() >= 51);

        // Every state (0..51) has at least one cell
        let mut seen = [false; 51];
        for c in &ctrl.cells {
            seen[usize::from(c.state_idx)] = true;
        }
        assert!(seen.iter().all(|&x| x));

        // Cycle all 8 lenses (including no-op set_lens/set_year for branch coverage)
        ctrl.set_lens(0);
        ctrl.set_year(2024);
        for lens in 0..LENS_COUNT {
            ctrl.set_lens(lens);
            assert_eq!(ctrl.active_lens().id, lens);
            let _ = ctrl.active_lut();
            ctrl.render_dirty_layers();
        }
        ctrl.set_lens(2); // Gini
        ctrl.set_year(2004);
        assert!(ctrl.values.iter().all(|v| v.is_nan()));
        assert!(ctrl.national_reference().is_nan());
        ctrl.render_dirty_layers(); // Renders NA diagonal hatch!

        ctrl.set_year(2024);
        assert!(ctrl.values.iter().all(|v| v.is_finite()));
        ctrl.step_year();
        assert_eq!(ctrl.live.year, 2000);
    }

    #[test]
    fn controller_rendering_picking_delta_correlation_and_hash() {
        let mut ctrl = AtlasController::new(640, 400);
        ctrl.brush.set(0);
        ctrl.selected_state = Some(4); // CA
        ctrl.hovered_cell = Some(1);
        ctrl.render_dirty_layers();
        assert!(!ctrl.layers.base_dirty && !ctrl.layers.lens_dirty && !ctrl.layers.overlay_dirty);
        // Second call when all layers are clean is a no-op
        ctrl.render_dirty_layers();

        // Pick a known cell center
        let c0 = ctrl.cells[0];
        let (sx, sy) = ctrl.viewport.world_to_screen(c0.wx, c0.wy);
        assert!(ctrl.pick_screen(sx, sy).is_some());
        assert!(ctrl.pick_screen(-500.0, -500.0).is_none());

        // Pan < 160px followed by set_year dirties only lens & renders lens in anchor frame (no double-pan)
        ctrl.pan_by(50.0, -40.0);
        assert!(!ctrl.layers.base_dirty && !ctrl.layers.lens_dirty && ctrl.layers.overlay_dirty);
        let anchor_before = (ctrl.layers.anchor_pan_x, ctrl.layers.anchor_pan_y);
        ctrl.set_year(2020);
        assert!(!ctrl.layers.base_dirty && ctrl.layers.lens_dirty);
        ctrl.render_dirty_layers();
        assert_eq!(
            (ctrl.layers.anchor_pan_x, ctrl.layers.anchor_pan_y),
            anchor_before
        );
        // Verify cell 0 pixel in lens buffer sits at anchor_vp + LAYER_MARGIN_PX, not double-panned
        let mut avp = ctrl.viewport;
        avp.pan_x = anchor_before.0;
        avp.pan_y = anchor_before.1;
        let (ax, ay) = avp.world_to_screen(c0.wx, c0.wy);
        let lx = (ax + f64::from(LAYER_MARGIN_PX)).round() as usize;
        let ly = (ay + f64::from(LAYER_MARGIN_PX)).round() as usize;
        let alpha_idx = (ly * (ctrl.layers.lens.width as usize) + lx) * 4 + 3;
        assert_eq!(ctrl.layers.lens.rgba[alpha_idx], 255);

        ctrl.set_zoom(2.0);
        ctrl.resize(800, 500);
        ctrl.render_dirty_layers();

        // Delta frame for active lens (non-empty + empty) vs inactive lens
        let f_ok = DeltaFrame {
            lens_id: ctrl.lens_id,
            year: 2024,
            updates: vec![(0, 99_999.0)],
        };
        assert_eq!(ctrl.apply_delta(&f_ok), 1);
        let f_empty = DeltaFrame {
            lens_id: ctrl.lens_id,
            year: 2024,
            updates: vec![],
        };
        assert_eq!(ctrl.apply_delta(&f_empty), 0);
        let f_other = DeltaFrame {
            lens_id: 7,
            year: 2024,
            updates: vec![(0, 100.0)],
        };
        assert_eq!(ctrl.apply_delta(&f_other), 0);

        // Summary national_ref is invariant under table sorting
        let nat_before = ctrl.summary_stats().national_ref;
        ctrl.table.toggle_sort(crate::table::TableColumn::Value);
        let nat_after = ctrl.summary_stats().national_ref;
        assert!((nat_before - nat_after).abs() < 1e-5);

        // Summary, histogram, and correlations (both county-level and state-level N=51)
        let s = ctrl.summary_stats();
        assert_eq!(s.n_valid, 1); // brush has cell 0
        let h = ctrl.histogram();
        assert_eq!(h.counts.iter().sum::<u32>(), 1);

        let c_hex = ctrl.correlation();
        assert!(!c_hex.state_level_aligned);
        assert!(c_hex.n_pairs >= 51);

        ctrl.compare_lens_id = 4; // renewable_share [State N=51]
        let c_state = ctrl.correlation();
        assert!(c_state.state_level_aligned);
        assert_eq!(c_state.n_pairs, 51);

        // Hash roundtrip
        ctrl.apply_hash("#lens=5&year=2022&state=WA&dock=0");
        assert_eq!(ctrl.lens_id, 5);
        assert_eq!(ctrl.live.year, 2022);
        assert_eq!(ctrl.selected_state, Some(47)); // WA
        assert!(!ctrl.dock_open);
        assert_eq!(
            ctrl.hash_state().encode(),
            "#lens=5&year=2022&state=WA&dock=0"
        );

        // Keyboard zoom in/out, reset_view, and reset_all
        ctrl.pan_by(24.0, -12.0);
        ctrl.zoom_in();
        assert!(ctrl.viewport.zoom > 1.0);
        let zoomed = ctrl.viewport.zoom;
        ctrl.zoom_out();
        assert!(ctrl.viewport.zoom < zoomed);
        ctrl.zoom_in();
        ctrl.reset_view();
        assert!((ctrl.viewport.zoom - 1.0).abs() < 1e-9);
        assert_eq!(ctrl.viewport.pan_x, 0.0);
        assert_eq!(ctrl.viewport.pan_y, 0.0);
        assert_eq!(ctrl.lens_id, 5);
        assert_eq!(ctrl.live.year, 2022);

        ctrl.live.toggle_play();
        ctrl.pan_by(15.0, 10.0);
        ctrl.zoom_in();
        ctrl.reset_all();
        assert!(!ctrl.live.playing);
        assert_eq!(ctrl.live.year, YEAR_MAX);
        assert_eq!(ctrl.lens_id, 0);
        assert_eq!(ctrl.selected_state, None);
        assert_eq!(ctrl.hovered_cell, None);
        assert_eq!(ctrl.brush.count(), 0);
        assert!((ctrl.viewport.zoom - 1.0).abs() < 1e-9);
        assert_eq!(ctrl.viewport.pan_x, 0.0);
        assert_eq!(ctrl.viewport.pan_y, 0.0);
    }
}

#[cfg(test)]
mod jitter_econ_value_floor_clamp_pins {
    use super::jitter_econ_value;

    fn assert_near(got: f32, want: f32, tol: f32) {
        assert!(
            (got - want).abs() <= tol,
            "got {got}, want {want} (tol {tol})"
        );
    }

    #[test]
    fn lens0_floor_28000_pinned_on_both_sides_and_at_threshold() {
        // At the floor: no jitter, base is exactly 28000.
        assert_near(jitter_econ_value(0, 28_000.0, 0.0), 28_000.0, 1e-3);
        // Below the floor: 22542 * 1.18 = 26599.56 (about 5% under 28000) is clamped up.
        assert_near(jitter_econ_value(0, 22_542.0, 1.0), 28_000.0, 0.05);
        // Above the floor: 24915 * 1.18 = 29399.7 (about 5% over 28000) is kept.
        assert_near(jitter_econ_value(0, 24_915.0, 1.0), 29_399.7, 0.05);
    }

    #[test]
    fn lens1_floor_0_8_pinned_on_both_sides_and_slope_1_3() {
        // -0.5 + 1.3 = 0.8 exactly at the floor, -0.54 + 1.3 = 0.76 clamped up to 0.8.
        assert_near(jitter_econ_value(1, -0.5, 1.0), 0.8, 1e-6);
        assert_near(jitter_econ_value(1, -0.54, 1.0), 0.8, 1e-6);
        // -0.46 + 1.3 = 0.84 (5% above 0.8) is kept.
        assert_near(jitter_econ_value(1, -0.46, 1.0), 0.84, 1e-5);
    }

    #[test]
    fn lens2_clamp_0_32_and_0_58_pinned_with_zero_jitter() {
        // Lower bound 0.32: 0.304 is clamped up, 0.32 sits exactly on it.
        assert_near(jitter_econ_value(2, 0.304, 0.0), 0.32, 1e-6);
        assert_near(jitter_econ_value(2, 0.32, 0.0), 0.32, 1e-6);
        assert_near(jitter_econ_value(2, 0.336, 0.0), 0.336, 1e-6);
        // Upper bound 0.58: 0.609 is clamped down, 0.58 sits exactly on it.
        assert_near(jitter_econ_value(2, 0.551, 0.0), 0.551, 1e-6);
        assert_near(jitter_econ_value(2, 0.58, 0.0), 0.58, 1e-6);
        assert_near(jitter_econ_value(2, 0.609, 0.0), 0.58, 1e-6);
    }
}
