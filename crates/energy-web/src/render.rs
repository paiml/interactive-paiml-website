//! Obsidian + Amber + Cyan + Emerald Canvas2D renderers for all 6 energy simulations.

#![cfg(target_arch = "wasm32")]

use crate::nuclear::{NuclearReactorSim, TRACE_LEN};
use crate::otto::IcEngineSim;
use crate::phev::{PhevMode, PhevPowertrainSim};
use crate::photosynthesis::PhotosynthesisSim;
use crate::solar::SolarBatterySim;
use crate::stirling::StirlingEngineSim;
use crate::EnergySim;
use std::f64::consts::{FRAC_PI_2, PI, TAU};
use web_sys::CanvasRenderingContext2d as Ctx;

const BG: &str = "#0a0a0a";
const PANEL: &str = "#141414";
const BORDER: &str = "#2e2b24";
const AMBER: &str = "#ffb000";
const CYAN: &str = "#38bdf8";
const EMERALD: &str = "#00d26a";
const CRIMSON: &str = "#ef4444";
const TEXT: &str = "#ebe7dd";
const MUTED: &str = "#9a958a";

/// Renders the active energy simulation onto a 2D canvas of logical size `(w, h)`.
pub fn draw_sim(ctx: &Ctx, sim: &EnergySim, w: f64, h: f64) {
    ctx.set_fill_style_str(BG);
    ctx.fill_rect(0.0, 0.0, w, h);

    match sim {
        EnergySim::Nuclear(s) => draw_nuclear(ctx, s, w, h),
        EnergySim::Photosynthesis(s) => draw_photosynthesis(ctx, s, w, h),
        EnergySim::Solar(s) => draw_solar(ctx, s, w, h),
        EnergySim::Otto(s) => draw_otto(ctx, s, w, h),
        EnergySim::Phev(s) => draw_phev(ctx, s, w, h),
        EnergySim::Stirling(s) => draw_stirling(ctx, s, w, h),
    }
}

fn draw_panel(ctx: &Ctx, x: f64, y: f64, w: f64, h: f64, title: &str) {
    ctx.set_fill_style_str(PANEL);
    ctx.fill_rect(x, y, w, h);
    ctx.set_stroke_style_str(BORDER);
    ctx.set_line_width(1.2);
    ctx.stroke_rect(x, y, w, h);
    ctx.set_fill_style_str(MUTED);
    ctx.set_font("600 11px monospace");
    let _ = ctx.fill_text(title, x + 10.0, y + 18.0);
}

fn draw_dot(ctx: &Ctx, x: f64, y: f64, r: f64, color: &str) {
    ctx.begin_path();
    let _ = ctx.arc(x, y, r, 0.0, TAU);
    ctx.set_fill_style_str(color);
    ctx.fill();
}

fn draw_nuclear(ctx: &Ctx, sim: &NuclearReactorSim, w: f64, h: f64) {
    let pad = 14.0;
    let half = (w - pad * 3.0) * 0.5;
    let ph = h - pad * 2.0;
    draw_panel(ctx, pad, pad, half, ph, "CORE LATTICE & CONTROL RODS");
    draw_panel(ctx, pad * 2.0 + half, pad, half, ph, "POINT KINETICS n(t)");

    // Reactor core lattice (left)
    let core_x = pad + 24.0;
    let core_y = pad + 34.0;
    let core_w = (half - 48.0).max(40.0);
    let core_h = (ph - 52.0).max(40.0);
    ctx.set_stroke_style_str(CYAN);
    ctx.set_line_width(1.5);
    ctx.stroke_rect(core_x, core_y, core_w, core_h);

    let glow = (sim.neutron_density / 1.5).clamp(0.12, 1.0);
    let cols = 7;
    let spacing = core_w / ((cols + 1) as f64);
    for i in 0..cols {
        let rx = core_x + spacing * ((i + 1) as f64);
        ctx.set_fill_style_str(if i % 2 == 0 { AMBER } else { CYAN });
        ctx.set_global_alpha(if i % 2 == 0 { glow } else { 0.35 + 0.5 * glow });
        ctx.fill_rect(rx - 4.0, core_y + 12.0, 8.0, core_h - 24.0);
    }
    ctx.set_global_alpha(1.0);

    // Control rods descending from top
    let rod_h = (core_h - 18.0) * sim.rod_insertion.clamp(0.0, 1.0);
    ctx.set_fill_style_str(if sim.scram_active { CRIMSON } else { TEXT });
    for i in [1, 3, 5] {
        let rx = core_x + spacing * ((i + 1) as f64);
        ctx.fill_rect(rx - 5.0, core_y, 10.0, rod_h);
    }

    // Power trace (right)
    let gx = pad * 2.0 + half + 18.0;
    let gy = pad + 32.0;
    let gw = (half - 32.0).max(40.0);
    let gh = (ph - 50.0).max(40.0);
    ctx.begin_path();
    for i in 0..TRACE_LEN {
        let idx = (sim.trace_head + i) % TRACE_LEN;
        let val = sim.power_trace[idx].clamp(0.0, 2.0);
        let px = gx + (i as f64 / ((TRACE_LEN - 1) as f64)) * gw;
        let py = gy + gh * (1.0 - val / 2.0);
        if i == 0 {
            ctx.move_to(px, py);
        } else {
            ctx.line_to(px, py);
        }
    }
    ctx.set_stroke_style_str(AMBER);
    ctx.set_line_width(2.2);
    ctx.stroke();
}

fn draw_photosynthesis(ctx: &Ctx, sim: &PhotosynthesisSim, w: f64, h: f64) {
    let pad = 14.0;
    let half = (w - pad * 3.0) * 0.5;
    let ph = h - pad * 2.0;
    draw_panel(ctx, pad, pad, half, ph, "CHLOROPLAST & CALVIN CYCLE");
    draw_panel(ctx, pad * 2.0 + half, pad, half, ph, "FvCB A / Ci CURVE");

    // Chloroplast + rotating Calvin wheel (left)
    let cx = pad + half * 0.5;
    let cy = pad + ph * 0.54;
    let radius = (half.min(ph) * 0.28).max(20.0);

    // Incoming photons
    let ray_count = if sim.shade_mode { 3 } else { 6 };
    ctx.set_stroke_style_str(AMBER);
    ctx.set_line_width(1.6);
    for i in 0..ray_count {
        let off = ((i as f64) - (ray_count as f64 - 1.0) * 0.5) * 14.0;
        let pulse = ((sim.phase * 1.8 + (i as f64) * 0.7) % 1.0) * 26.0;
        ctx.begin_path();
        ctx.move_to(cx + off - 18.0, pad + 26.0 + pulse);
        ctx.line_to(cx + off - 4.0, pad + 44.0 + pulse);
        ctx.stroke();
    }

    ctx.begin_path();
    let _ = ctx.arc(cx, cy, radius, 0.0, TAU);
    ctx.set_stroke_style_str(EMERALD);
    ctx.set_line_width(2.5);
    ctx.stroke();

    for k in 0..6 {
        let ang = sim.phase + (k as f64) * (TAU / 6.0);
        let px = cx + radius * ang.cos();
        let py = cy + radius * ang.sin();
        draw_dot(ctx, px, py, 5.0, if k % 2 == 0 { CYAN } else { EMERALD });
    }

    // FvCB A/Ci curve (right)
    let gx = pad * 2.0 + half + 18.0;
    let gy = pad + 32.0;
    let gw = (half - 32.0).max(40.0);
    let gh = (ph - 50.0).max(40.0);
    ctx.begin_path();
    for i in 0..=48 {
        let ci = 50.0 + (i as f64 / 48.0) * 850.0;
        let (_, _, a) = PhotosynthesisSim::evaluate_fvcb(ci, sim.ppfd);
        let px = gx + ((ci - 50.0) / 850.0) * gw;
        let py = gy + gh * (1.0 - ((a + 5.0) / 50.0).clamp(0.0, 1.0));
        if i == 0 {
            ctx.move_to(px, py);
        } else {
            ctx.line_to(px, py);
        }
    }
    ctx.set_stroke_style_str(EMERALD);
    ctx.set_line_width(2.2);
    ctx.stroke();

    let cur_x = gx + ((sim.ci_ppm - 50.0) / 850.0).clamp(0.0, 1.0) * gw;
    let cur_y = gy + gh * (1.0 - ((sim.assimilation + 5.0) / 50.0).clamp(0.0, 1.0));
    draw_dot(ctx, cur_x, cur_y, 5.5, AMBER);
}

fn draw_solar(ctx: &Ctx, sim: &SolarBatterySim, w: f64, h: f64) {
    let pad = 14.0;
    let left_w = (w - pad * 3.0) * 0.68;
    let right_w = (w - pad * 3.0) - left_w;
    let ph = h - pad * 2.0;
    draw_panel(ctx, pad, pad, left_w, ph, "24H SOLAR PV & DUCK-CURVE LOAD");
    draw_panel(ctx, pad * 2.0 + left_w, pad, right_w, ph, "LI-ION SoC");

    let gx = pad + 16.0;
    let gy = pad + 32.0;
    let gw = (left_w - 30.0).max(40.0);
    let gh = (ph - 48.0).max(40.0);

    // PV curve
    ctx.begin_path();
    for i in 0..=48 {
        let hr = (i as f64) * 0.5;
        let pv = SolarBatterySim::solar_kw(hr, sim.cloud_cover);
        let px = gx + (hr / 24.0) * gw;
        let py = gy + gh * (1.0 - (pv / 10.0).clamp(0.0, 1.0));
        if i == 0 {
            ctx.move_to(px, py);
        } else {
            ctx.line_to(px, py);
        }
    }
    ctx.set_stroke_style_str(AMBER);
    ctx.set_line_width(2.2);
    ctx.stroke();

    // Load curve
    ctx.begin_path();
    for i in 0..=48 {
        let hr = (i as f64) * 0.5;
        let ld = SolarBatterySim::load_kw(hr);
        let px = gx + (hr / 24.0) * gw;
        let py = gy + gh * (1.0 - (ld / 10.0).clamp(0.0, 1.0));
        if i == 0 {
            ctx.move_to(px, py);
        } else {
            ctx.line_to(px, py);
        }
    }
    ctx.set_stroke_style_str(CYAN);
    ctx.set_line_width(2.0);
    ctx.stroke();

    // Current hour marker
    let hx = gx + (sim.hour / 24.0) * gw;
    ctx.begin_path();
    ctx.move_to(hx, gy);
    ctx.line_to(hx, gy + gh);
    ctx.set_stroke_style_str(EMERALD);
    ctx.set_line_width(1.4);
    ctx.stroke();

    // Battery SoC vertical gauge (right)
    let bx = pad * 2.0 + left_w + right_w * 0.28;
    let bw = right_w * 0.44;
    let by = pad + 38.0;
    let bh = (ph - 64.0).max(40.0);
    ctx.set_stroke_style_str(BORDER);
    ctx.set_line_width(2.0);
    ctx.stroke_rect(bx, by, bw, bh);
    let fill_h = bh * sim.soc.clamp(0.0, 1.0);
    ctx.set_fill_style_str(if sim.p_batt_kw >= 0.0 { EMERALD } else { AMBER });
    ctx.fill_rect(
        bx + 3.0,
        by + bh - fill_h + 3.0,
        (bw - 6.0).max(2.0),
        (fill_h - 6.0).max(2.0),
    );
}

fn draw_otto(ctx: &Ctx, sim: &IcEngineSim, w: f64, h: f64) {
    let pad = 14.0;
    let half = (w - pad * 3.0) * 0.5;
    let ph = h - pad * 2.0;
    draw_panel(ctx, pad, pad, half, ph, "4-STROKE CYLINDER");
    draw_panel(ctx, pad * 2.0 + half, pad, half, ph, "OTTO P-V LOOP");

    // Cylinder + piston (left)
    let cx = pad + half * 0.5;
    let cyl_w = (half * 0.42).clamp(44.0, 96.0);
    let cyl_top = pad + 36.0;
    let cyl_h = (ph * 0.58).max(60.0);
    let stroke_frac = 0.5 * (1.0 - sim.crank_rad.cos());
    let piston_y = cyl_top + 14.0 + stroke_frac * (cyl_h - 38.0);

    // Combustion chamber tint
    let chamber_color = match sim.stroke_index() {
        0 => "rgba(56, 189, 248, 0.25)",
        1 => "rgba(255, 176, 0, 0.25)",
        2 => "rgba(239, 68, 68, 0.45)",
        _ => "rgba(154, 149, 138, 0.22)",
    };
    ctx.set_fill_style_str(chamber_color);
    ctx.fill_rect(
        cx - cyl_w * 0.5,
        cyl_top,
        cyl_w,
        (piston_y - cyl_top).max(4.0),
    );

    // Cylinder walls + piston crown
    ctx.set_stroke_style_str(TEXT);
    ctx.set_line_width(2.0);
    ctx.stroke_rect(cx - cyl_w * 0.5, cyl_top, cyl_w, cyl_h);
    ctx.set_fill_style_str(AMBER);
    ctx.fill_rect(cx - cyl_w * 0.46, piston_y, cyl_w * 0.92, 18.0);

    // Spark flash near TDC power stroke
    if (sim.crank_rad - 2.0 * PI).abs() < 0.35 {
        draw_dot(ctx, cx, cyl_top + 7.0, 7.0, AMBER);
    }

    // P-V indicator loop (right)
    let gx = pad * 2.0 + half + 18.0;
    let gy = pad + 32.0;
    let gw = (half - 32.0).max(40.0);
    let gh = (ph - 50.0).max(40.0);
    let r = sim.compression_ratio;
    let p_max = 120.0;

    ctx.begin_path();
    for i in 0..=80 {
        let th = (i as f64 / 80.0) * 4.0 * PI;
        let (v, p) = sim.pv_at(th);
        let px = gx + ((v - 1.0) / (r - 1.0).max(1.0)) * gw;
        let py = gy + gh * (1.0 - (p / p_max).clamp(0.0, 1.0));
        if i == 0 {
            ctx.move_to(px, py);
        } else {
            ctx.line_to(px, py);
        }
    }
    ctx.set_stroke_style_str(CYAN);
    ctx.set_line_width(2.0);
    ctx.stroke();

    let cur_x = gx + ((sim.volume_norm - 1.0) / (r - 1.0).max(1.0)) * gw;
    let cur_y = gy + gh * (1.0 - (sim.pressure_bar / p_max).clamp(0.0, 1.0));
    draw_dot(ctx, cur_x, cur_y, 5.5, AMBER);
}

fn draw_phev(ctx: &Ctx, sim: &PhevPowertrainSim, w: f64, h: f64) {
    let pad = 14.0;
    let pw = w - pad * 2.0;
    let ph = h - pad * 2.0;
    draw_panel(ctx, pad, pad, pw, ph, "ECMS POWER-SPLIT DRIVETRAIN");

    let cy_ev = pad + ph * 0.36;
    let cy_ice = pad + ph * 0.68;
    let x_src = pad + pw * 0.16;
    let x_mid = pad + pw * 0.50;
    let x_whl = pad + pw * 0.84;

    // Power flow links
    let ev_color = match sim.mode {
        PhevMode::RegenBraking => EMERALD,
        _ => CYAN,
    };
    ctx.set_stroke_style_str(ev_color);
    ctx.set_line_width(3.0);
    ctx.begin_path();
    ctx.move_to(x_src, cy_ev);
    ctx.line_to(x_mid, cy_ev);
    ctx.line_to(x_whl, pad + ph * 0.52);
    ctx.stroke();

    ctx.set_stroke_style_str(if sim.p_ice_kw > 0.5 { AMBER } else { BORDER });
    ctx.set_line_width(if sim.p_ice_kw > 0.5 { 3.0 } else { 1.5 });
    ctx.begin_path();
    ctx.move_to(x_src, cy_ice);
    ctx.line_to(x_mid, cy_ice);
    ctx.line_to(x_whl, pad + ph * 0.52);
    ctx.stroke();

    // Nodes
    draw_dot(ctx, x_src, cy_ev, 16.0, EMERALD);
    draw_dot(ctx, x_src, cy_ice, 16.0, AMBER);
    draw_dot(ctx, x_mid, pad + ph * 0.52, 18.0, CYAN);
    draw_dot(ctx, x_whl, pad + ph * 0.52, 18.0, TEXT);

    // SoC bar along bottom
    let bar_x = pad + 20.0;
    let bar_y = pad + ph - 26.0;
    let bar_w = (pw - 40.0).max(40.0);
    ctx.set_stroke_style_str(BORDER);
    ctx.stroke_rect(bar_x, bar_y, bar_w, 12.0);
    ctx.set_fill_style_str(EMERALD);
    ctx.fill_rect(
        bar_x + 1.0,
        bar_y + 1.0,
        (bar_w - 2.0) * sim.soc.clamp(0.0, 1.0),
        10.0,
    );
}

fn draw_stirling(ctx: &Ctx, sim: &StirlingEngineSim, w: f64, h: f64) {
    let pad = 14.0;
    let half = (w - pad * 3.0) * 0.5;
    let ph = h - pad * 2.0;
    draw_panel(ctx, pad, pad, half, ph, "90° HOT/COLD PISTONS & REGEN");
    draw_panel(ctx, pad * 2.0 + half, pad, half, ph, "SCHMIDT P-V LOOP");

    // Hot piston (left) and Cold piston (right) with regenerator mesh in between
    let y_top = pad + 40.0;
    let cyl_h = (ph - 64.0).max(50.0);
    let cyl_w = (half * 0.24).clamp(28.0, 64.0);
    let x_hot = pad + half * 0.25 - cyl_w * 0.5;
    let x_cold = pad + half * 0.75 - cyl_w * 0.5;

    let hot_frac = 0.5 * (1.0 - sim.theta.cos());
    let cold_frac = 0.5 * (1.0 - (sim.theta - FRAC_PI_2).cos());

    ctx.set_stroke_style_str(AMBER);
    ctx.set_line_width(2.0);
    ctx.stroke_rect(x_hot, y_top, cyl_w, cyl_h);
    ctx.set_fill_style_str(AMBER);
    ctx.fill_rect(
        x_hot + 3.0,
        y_top + 10.0 + hot_frac * (cyl_h - 32.0),
        cyl_w - 6.0,
        14.0,
    );

    ctx.set_stroke_style_str(CYAN);
    ctx.stroke_rect(x_cold, y_top, cyl_w, cyl_h);
    ctx.set_fill_style_str(CYAN);
    ctx.fill_rect(
        x_cold + 3.0,
        y_top + 10.0 + cold_frac * (cyl_h - 32.0),
        cyl_w - 6.0,
        14.0,
    );

    // Regenerator mesh connecting top chambers
    ctx.set_stroke_style_str(EMERALD);
    ctx.set_line_width(3.0);
    ctx.begin_path();
    ctx.move_to(x_hot + cyl_w, y_top + 12.0);
    ctx.line_to(x_cold, y_top + 12.0);
    ctx.stroke();

    // Schmidt P-V loop (right)
    let gx = pad * 2.0 + half + 18.0;
    let gy = pad + 32.0;
    let gw = (half - 32.0).max(40.0);
    let gh = (ph - 50.0).max(40.0);
    let v_min = 80.0;
    let v_max = 330.0;
    let p_max = 18.0;

    ctx.begin_path();
    for i in 0..=72 {
        let th = (i as f64 / 72.0) * TAU;
        let (v_cm3, p_bar) = sim.pv_at(th);
        let px = gx + ((v_cm3 - v_min) / (v_max - v_min)).clamp(0.0, 1.0) * gw;
        let py = gy + gh * (1.0 - (p_bar / p_max).clamp(0.0, 1.0));
        if i == 0 {
            ctx.move_to(px, py);
        } else {
            ctx.line_to(px, py);
        }
    }
    ctx.set_stroke_style_str(EMERALD);
    ctx.set_line_width(2.2);
    ctx.stroke();

    let (cur_v, cur_p) = sim.pv_at(sim.theta);
    let cx = gx + ((cur_v - v_min) / (v_max - v_min)).clamp(0.0, 1.0) * gw;
    let cy = gy + gh * (1.0 - (cur_p / p_max).clamp(0.0, 1.0));
    draw_dot(ctx, cx, cy, 5.5, AMBER);
}
