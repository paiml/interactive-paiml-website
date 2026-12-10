//! Deterministic SVG architecture/domain posters (<= 4,000 B) and favicon.
//! Every color is drawn exclusively from `Tokens`; zero active SVG content.

use crate::content::{
    CheatSheetEntry, Content, FinanceEntry, GameEntry, MathEntry, ModelEntry, SimulationEntry,
    SolutionEntry, TerminalEntry, Tokens,
};
use crate::html::escape_text;
use std::sync::{Arc, OnceLock};

/// OpenGraph / Twitter summary_large_image width in pixels.
pub const OG_PNG_WIDTH: u32 = 1200;
/// OpenGraph / Twitter summary_large_image height in pixels.
pub const OG_PNG_HEIGHT: u32 = 630;
/// Maximum allowed OpenGraph PNG byte budget (300 KB).
pub const MAX_OG_PNG_BYTES: usize = 307_200;

const FONT_MONO_REGULAR: &[u8] = include_bytes!("../fonts/LiberationMono-Regular.ttf");
const FONT_MONO_BOLD: &[u8] = include_bytes!("../fonts/LiberationMono-Bold.ttf");

fn hash_seed(s: &str) -> u64 {
    let mut h: u64 = 0xcbf29ce484222325;
    for b in s.bytes() {
        h ^= u64::from(b);
        h = h.wrapping_mul(0x100000001b3);
    }
    h
}

fn family_color<'a>(family: &str, t: &'a Tokens) -> &'a str {
    const TABLE: &[(&str, u8)] = &[
        ("trees", 1),
        ("queueing", 1),
        ("bayesian", 1),
        ("labs", 1),
        ("clustering", 2),
        ("optimization", 2),
        ("timeseries", 2),
        ("dynamical", 2),
        ("neural", 3),
        ("montecarlo", 3),
    ];
    let slot = TABLE
        .iter()
        .find(|&&(k, _)| k == family)
        .map_or(0, |&(_, v)| v);
    match slot {
        1 => &t.green,
        2 => &t.blue,
        3 => &t.coral,
        _ => &t.accent,
    }
}

fn model_classical_graphic(family: &str, phase: i32, t: &Tokens, accent: &str) -> Option<String> {
    match family {
        "linear" => Some(format!(
            "<line x1=\"70\" y1=\"250\" x2=\"570\" y2=\"250\" stroke=\"{}\" stroke-width=\"1.5\"/>\
             <line x1=\"70\" y1=\"80\" x2=\"70\" y2=\"250\" stroke=\"{}\" stroke-width=\"1.5\"/>\
             <line x1=\"90\" y1=\"{}\" x2=\"550\" y2=\"{}\" stroke=\"{accent}\" stroke-width=\"3\"/>\
             <circle cx=\"140\" cy=\"{}\" r=\"5\" fill=\"{}\"/>\
             <circle cx=\"230\" cy=\"{}\" r=\"5\" fill=\"{}\"/>\
             <circle cx=\"330\" cy=\"{}\" r=\"5\" fill=\"{}\"/>\
             <circle cx=\"430\" cy=\"{}\" r=\"5\" fill=\"{}\"/>\
             <circle cx=\"510\" cy=\"{}\" r=\"5\" fill=\"{}\"/>",
            t.border_subtle,
            t.border_subtle,
            230 - phase * 4,
            95 + phase * 4,
            210 - phase * 3,
            t.blue,
            188 - phase * 2,
            t.green,
            160 + phase * 2,
            t.blue,
            135 - phase * 3,
            t.green,
            110 + phase * 2,
            t.coral
        )),
        "trees" => Some(format!(
            "<line x1=\"320\" y1=\"95\" x2=\"200\" y2=\"165\" stroke=\"{}\" stroke-width=\"2\"/>\
             <line x1=\"320\" y1=\"95\" x2=\"440\" y2=\"165\" stroke=\"{}\" stroke-width=\"2\"/>\
             <line x1=\"200\" y1=\"165\" x2=\"140\" y2=\"235\" stroke=\"{}\" stroke-width=\"2\"/>\
             <line x1=\"200\" y1=\"165\" x2=\"260\" y2=\"235\" stroke=\"{}\" stroke-width=\"2\"/>\
             <line x1=\"440\" y1=\"165\" x2=\"380\" y2=\"235\" stroke=\"{}\" stroke-width=\"2\"/>\
             <line x1=\"440\" y1=\"165\" x2=\"500\" y2=\"235\" stroke=\"{}\" stroke-width=\"2\"/>\
             <rect x=\"290\" y=\"80\" width=\"60\" height=\"28\" rx=\"4\" fill=\"{}\" stroke=\"{accent}\"/>\
             <rect x=\"170\" y=\"151\" width=\"60\" height=\"28\" rx=\"4\" fill=\"{}\" stroke=\"{}\"/>\
             <rect x=\"410\" y=\"151\" width=\"60\" height=\"28\" rx=\"4\" fill=\"{}\" stroke=\"{}\"/>\
             <circle cx=\"140\" cy=\"235\" r=\"10\" fill=\"{accent}\"/>\
             <circle cx=\"260\" cy=\"235\" r=\"10\" fill=\"{}\"/>\
             <circle cx=\"380\" cy=\"235\" r=\"10\" fill=\"{}\"/>\
             <circle cx=\"500\" cy=\"235\" r=\"10\" fill=\"{accent}\"/>",
            t.border_subtle,
            t.border_subtle,
            t.border_subtle,
            t.border_subtle,
            t.border_subtle,
            t.border_subtle,
            t.bg_elev,
            t.bg_elev,
            t.blue,
            t.bg_elev,
            t.blue,
            t.blue,
            t.coral
        )),
        "clustering" => Some(format!(
            "<circle cx=\"190\" cy=\"150\" r=\"46\" fill=\"none\" stroke=\"{accent}\" stroke-dasharray=\"5 4\" stroke-width=\"1.5\"/>\
             <circle cx=\"340\" cy=\"195\" r=\"44\" fill=\"none\" stroke=\"{}\" stroke-dasharray=\"5 4\" stroke-width=\"1.5\"/>\
             <circle cx=\"465\" cy=\"135\" r=\"40\" fill=\"none\" stroke=\"{}\" stroke-dasharray=\"5 4\" stroke-width=\"1.5\"/>\
             <circle cx=\"178\" cy=\"142\" r=\"5\" fill=\"{accent}\"/><circle cx=\"205\" cy=\"160\" r=\"5\" fill=\"{accent}\"/>\
             <circle cx=\"328\" cy=\"190\" r=\"5\" fill=\"{}\"/><circle cx=\"355\" cy=\"206\" r=\"5\" fill=\"{}\"/>\
             <circle cx=\"456\" cy=\"128\" r=\"5\" fill=\"{}\"/><circle cx=\"476\" cy=\"146\" r=\"5\" fill=\"{}\"/>",
            t.green, t.coral, t.green, t.green, t.coral, t.coral
        )),
        _ => None,
    }
}

fn model_modern_graphic(family: &str, phase: i32, t: &Tokens, accent: &str) -> String {
    match family {
        "neural" => format!(
            "<line x1=\"150\" y1=\"115\" x2=\"320\" y2=\"110\" stroke=\"{}\" stroke-width=\"1.2\"/>\
             <line x1=\"150\" y1=\"115\" x2=\"320\" y2=\"170\" stroke=\"{}\" stroke-width=\"1.2\"/>\
             <line x1=\"150\" y1=\"215\" x2=\"320\" y2=\"170\" stroke=\"{}\" stroke-width=\"1.2\"/>\
             <line x1=\"150\" y1=\"215\" x2=\"320\" y2=\"230\" stroke=\"{}\" stroke-width=\"1.2\"/>\
             <line x1=\"320\" y1=\"110\" x2=\"490\" y2=\"145\" stroke=\"{accent}\" stroke-width=\"1.8\"/>\
             <line x1=\"320\" y1=\"170\" x2=\"490\" y2=\"145\" stroke=\"{accent}\" stroke-width=\"1.8\"/>\
             <line x1=\"320\" y1=\"230\" x2=\"490\" y2=\"200\" stroke=\"{}\" stroke-width=\"1.8\"/>\
             <circle cx=\"150\" cy=\"115\" r=\"11\" fill=\"{}\" stroke=\"{}\"/>\
             <circle cx=\"150\" cy=\"215\" r=\"11\" fill=\"{}\" stroke=\"{}\"/>\
             <circle cx=\"320\" cy=\"110\" r=\"11\" fill=\"{}\" stroke=\"{accent}\"/>\
             <circle cx=\"320\" cy=\"170\" r=\"11\" fill=\"{}\" stroke=\"{accent}\"/>\
             <circle cx=\"320\" cy=\"230\" r=\"11\" fill=\"{}\" stroke=\"{accent}\"/>\
             <circle cx=\"490\" cy=\"145\" r=\"12\" fill=\"{accent}\"/>\
             <circle cx=\"490\" cy=\"200\" r=\"12\" fill=\"{}\"/>",
            t.border_subtle,
            t.border_subtle,
            t.border_subtle,
            t.border_subtle,
            t.blue,
            t.bg_elev,
            t.blue,
            t.bg_elev,
            t.blue,
            t.bg_elev,
            t.bg_elev,
            t.bg_elev,
            t.green
        ),
        "timeseries" => format!(
            "<polyline fill=\"none\" stroke=\"{}\" stroke-width=\"1.5\" points=\"70,245 570,245\"/>\
             <polyline fill=\"none\" stroke=\"{accent}\" stroke-width=\"2.5\" points=\"80,190 130,{} 190,{} 250,{} 310,{} 370,{} 430,{} 490,{} 550,120\"/>",
            t.border_subtle,
            165 + phase * 3,
            205 - phase * 2,
            145 + phase * 2,
            180 - phase * 3,
            130 + phase * 2,
            165 - phase * 2,
            115 + phase * 2
        ),
        "bayesian" => format!(
            "<path d=\"M 80 245 Q 200 240 280 115 T 480 240 L 560 245\" fill=\"none\" stroke=\"{accent}\" stroke-width=\"2.8\"/>\
             <path d=\"M 80 245 Q 240 242 350 145 T 530 242\" fill=\"none\" stroke=\"{}\" stroke-width=\"2\" stroke-dasharray=\"6 4\"/>\
             <line x1=\"80\" y1=\"245\" x2=\"560\" y2=\"245\" stroke=\"{}\" stroke-width=\"1.5\"/>",
            t.blue, t.border_subtle
        ),
        _ => format!(
            "<rect x=\"90\" y=\"105\" width=\"96\" height=\"36\" rx=\"4\" fill=\"{}\" stroke=\"{accent}\"/>\
             <rect x=\"210\" y=\"105\" width=\"96\" height=\"36\" rx=\"4\" fill=\"{}\" stroke=\"{}\"/>\
             <rect x=\"330\" y=\"105\" width=\"96\" height=\"36\" rx=\"4\" fill=\"{}\" stroke=\"{}\"/>\
             <rect x=\"450\" y=\"105\" width=\"96\" height=\"36\" rx=\"4\" fill=\"{}\" stroke=\"{}\"/>\
             <rect x=\"150\" y=\"185\" width=\"340\" height=\"42\" rx=\"4\" fill=\"{}\" stroke=\"{accent}\" stroke-width=\"2\"/>",
            t.bg_elev, t.bg_elev, t.blue, t.bg_elev, t.green, t.bg_elev, t.coral, t.bg_elev
        ),
    }
}

fn model_graphic(m: &ModelEntry, t: &Tokens, accent: &str) -> String {
    let phase = (hash_seed(&m.slug) % 7) as i32;
    if let Some(svg) = model_classical_graphic(&m.family, phase, t, accent) {
        return svg;
    }
    model_modern_graphic(&m.family, phase, t, accent)
}

fn sim_automata_graphic(slug: &str, t: &Tokens) -> Option<String> {
    match slug {
        "game-of-life-2d" => Some(format!(
            "<rect x=\"120\" y=\"84\" width=\"400\" height=\"180\" fill=\"{}\" stroke=\"{}\"/>\
             <rect x=\"152\" y=\"114\" width=\"18\" height=\"18\" fill=\"{acc}\"/><rect x=\"152\" y=\"134\" width=\"18\" height=\"18\" fill=\"{acc}\"/>\
             <rect x=\"172\" y=\"114\" width=\"18\" height=\"18\" fill=\"{acc}\"/><rect x=\"172\" y=\"134\" width=\"18\" height=\"18\" fill=\"{acc}\"/>\
             <rect x=\"256\" y=\"104\" width=\"18\" height=\"18\" fill=\"{grn}\"/><rect x=\"276\" y=\"124\" width=\"18\" height=\"18\" fill=\"{grn}\"/>\
             <rect x=\"236\" y=\"144\" width=\"18\" height=\"18\" fill=\"{grn}\"/><rect x=\"256\" y=\"144\" width=\"18\" height=\"18\" fill=\"{grn}\"/><rect x=\"276\" y=\"144\" width=\"18\" height=\"18\" fill=\"{grn}\"/>\
             <rect x=\"368\" y=\"174\" width=\"18\" height=\"18\" fill=\"{blu}\"/><rect x=\"388\" y=\"194\" width=\"18\" height=\"18\" fill=\"{blu}\"/>\
             <rect x=\"348\" y=\"214\" width=\"18\" height=\"18\" fill=\"{blu}\"/><rect x=\"368\" y=\"214\" width=\"18\" height=\"18\" fill=\"{blu}\"/><rect x=\"388\" y=\"214\" width=\"18\" height=\"18\" fill=\"{blu}\"/>",
            t.bg_elev, t.border_subtle, acc = t.accent, grn = t.green, blu = t.blue
        )),
        "mdp-value-iteration" => Some(format!(
            "<rect x=\"120\" y=\"84\" width=\"400\" height=\"180\" fill=\"{elev}\" stroke=\"{bdr}\"/>\
             <rect x=\"136\" y=\"96\" width=\"58\" height=\"36\" fill=\"{acc}\" fill-opacity=\"0.22\" stroke=\"{bdr}\"/>\
             <rect x=\"202\" y=\"96\" width=\"58\" height=\"36\" fill=\"{acc}\" fill-opacity=\"0.35\" stroke=\"{bdr}\"/>\
             <rect x=\"268\" y=\"96\" width=\"58\" height=\"36\" fill=\"{acc}\" fill-opacity=\"0.55\" stroke=\"{bdr}\"/>\
             <rect x=\"446\" y=\"96\" width=\"58\" height=\"36\" fill=\"{grn}\" fill-opacity=\"0.45\" stroke=\"{grn}\"/>\
             <rect x=\"446\" y=\"142\" width=\"58\" height=\"36\" fill=\"{cor}\" fill-opacity=\"0.40\" stroke=\"{cor}\"/>\
             <polyline points=\"165,244 165,114 475,114\" fill=\"none\" stroke=\"{grn}\" stroke-width=\"2.5\"/>\
             <circle cx=\"165\" cy=\"244\" r=\"7\" fill=\"{acc}\"/><circle cx=\"475\" cy=\"114\" r=\"8\" fill=\"{grn}\"/>",
            elev = t.bg_elev, bdr = t.border_subtle, acc = t.accent, grn = t.green, cor = t.coral
        )),
        "pid-inverted-pendulum" => Some(format!(
            "<rect x=\"120\" y=\"84\" width=\"400\" height=\"180\" fill=\"{elev}\" stroke=\"{bdr}\"/>\
             <line x1=\"156\" y1=\"228\" x2=\"484\" y2=\"228\" stroke=\"{mut}\" stroke-width=\"2.5\"/>\
             <line x1=\"320\" y1=\"214\" x2=\"282\" y2=\"116\" stroke=\"{bdr}\" stroke-dasharray=\"5 4\" stroke-width=\"1.5\"/>\
             <line x1=\"320\" y1=\"214\" x2=\"358\" y2=\"116\" stroke=\"{bdr}\" stroke-dasharray=\"5 4\" stroke-width=\"1.5\"/>\
             <rect x=\"294\" y=\"212\" width=\"52\" height=\"16\" rx=\"3\" fill=\"{blu}\" fill-opacity=\"0.35\" stroke=\"{blu}\" stroke-width=\"2\"/>\
             <line x1=\"320\" y1=\"214\" x2=\"334\" y2=\"118\" stroke=\"{acc}\" stroke-width=\"4\"/>\
             <circle cx=\"334\" cy=\"118\" r=\"9\" fill=\"{grn}\"/>",
            elev = t.bg_elev, bdr = t.border_subtle, mut = t.text_muted, blu = t.blue, acc = t.accent, grn = t.green
        )),
        "wave-equation-2d" => Some(format!(
            "<rect x=\"120\" y=\"84\" width=\"400\" height=\"180\" fill=\"{elev}\" stroke=\"{bdr}\"/>\
             <circle cx=\"250\" cy=\"174\" r=\"20\" fill=\"none\" stroke=\"{acc}\" stroke-width=\"2.5\"/>\
             <circle cx=\"250\" cy=\"174\" r=\"42\" fill=\"none\" stroke=\"{blu}\" stroke-width=\"2\"/>\
             <circle cx=\"250\" cy=\"174\" r=\"66\" fill=\"none\" stroke=\"{grn}\" stroke-width=\"1.6\"/>\
             <circle cx=\"390\" cy=\"174\" r=\"22\" fill=\"none\" stroke=\"{blu}\" stroke-width=\"2\"/>\
             <circle cx=\"390\" cy=\"174\" r=\"46\" fill=\"none\" stroke=\"{acc}\" stroke-width=\"1.8\"/>\
             <circle cx=\"250\" cy=\"174\" r=\"6\" fill=\"{acc}\"/>",
            elev = t.bg_elev, bdr = t.border_subtle, acc = t.accent, blu = t.blue, grn = t.green
        )),
        _ => None,
    }
}

fn sim_wave_chaos_graphic(slug: &str, t: &Tokens) -> Option<String> {
    match slug {
        "reaction-diffusion-gs" => Some(format!(
            "<rect x=\"120\" y=\"84\" width=\"400\" height=\"180\" fill=\"{elev}\" stroke=\"{bdr}\"/>\
             <circle cx=\"215\" cy=\"144\" r=\"24\" fill=\"{acc}\" fill-opacity=\"0.24\" stroke=\"{acc}\" stroke-width=\"2\"/>\
             <circle cx=\"290\" cy=\"192\" r=\"28\" fill=\"{blu}\" fill-opacity=\"0.22\" stroke=\"{blu}\" stroke-width=\"2\"/>\
             <circle cx=\"392\" cy=\"138\" r=\"22\" fill=\"{grn}\" fill-opacity=\"0.22\" stroke=\"{grn}\" stroke-width=\"2\"/>\
             <path d=\"M 170 218 Q 225 170 280 218 T 390 198 T 470 220\" fill=\"none\" stroke=\"{acc}\" stroke-width=\"2.4\"/>\
             <circle cx=\"215\" cy=\"144\" r=\"7\" fill=\"{acc}\"/><circle cx=\"392\" cy=\"138\" r=\"7\" fill=\"{grn}\"/>",
            elev = t.bg_elev, bdr = t.border_subtle, acc = t.accent, blu = t.blue, grn = t.green
        )),
        "brachistochrone-lab" => Some(format!(
            "<rect x=\"120\" y=\"84\" width=\"400\" height=\"180\" fill=\"{elev}\" stroke=\"{bdr}\"/>\
             <line x1=\"160\" y1=\"106\" x2=\"480\" y2=\"226\" stroke=\"{mut}\" stroke-width=\"2\" stroke-dasharray=\"5 4\"/>\
             <path d=\"M 160 106 Q 270 194 480 226\" fill=\"none\" stroke=\"{blu}\" stroke-width=\"2.4\"/>\
             <path d=\"M 160 106 C 175 236 330 264 480 226\" fill=\"none\" stroke=\"{acc}\" stroke-width=\"3\"/>\
             <circle cx=\"288\" cy=\"154\" r=\"7\" fill=\"{mut}\"/>\
             <circle cx=\"324\" cy=\"184\" r=\"7\" fill=\"{blu}\"/>\
             <circle cx=\"362\" cy=\"234\" r=\"8\" fill=\"{grn}\"/>",
            elev = t.bg_elev, bdr = t.border_subtle, mut = t.text_muted, blu = t.blue, acc = t.accent, grn = t.green
        )),
        "mandelbrot-zoom" => Some(format!(
            "<rect x=\"120\" y=\"84\" width=\"400\" height=\"180\" fill=\"{elev}\" stroke=\"{bdr}\"/>\
             <circle cx=\"320\" cy=\"174\" r=\"68\" fill=\"none\" stroke=\"{grn}\" stroke-width=\"1.6\" stroke-dasharray=\"5 4\"/>\
             <circle cx=\"338\" cy=\"174\" r=\"36\" fill=\"{blu}\" fill-opacity=\"0.24\" stroke=\"{blu}\" stroke-width=\"2.2\"/>\
             <circle cx=\"288\" cy=\"174\" r=\"18\" fill=\"{acc}\" fill-opacity=\"0.30\" stroke=\"{acc}\" stroke-width=\"2\"/>\
             <circle cx=\"262\" cy=\"174\" r=\"7\" fill=\"{cor}\"/>\
             <path d=\"M 338 174 Q 312 134 288 174 Q 312 214 338 174\" fill=\"none\" stroke=\"{acc}\" stroke-width=\"2\"/>",
            elev = t.bg_elev, bdr = t.border_subtle, grn = t.green, blu = t.blue, acc = t.accent, cor = t.coral
        )),
        _ => None,
    }
}

fn sim_path_bio_graphic(slug: &str, t: &Tokens) -> Option<String> {
    match slug {
        "astar-dijkstra-lab" => Some(format!(
            "<rect x=\"84\" y=\"92\" width=\"212\" height=\"164\" fill=\"{elev}\" stroke=\"{bdr}\"/>\
             <rect x=\"344\" y=\"92\" width=\"212\" height=\"164\" fill=\"{elev}\" stroke=\"{bdr}\"/>\
             <rect x=\"152\" y=\"132\" width=\"46\" height=\"64\" fill=\"{cor}\" fill-opacity=\"0.26\" stroke=\"{cor}\"/>\
             <rect x=\"412\" y=\"132\" width=\"46\" height=\"64\" fill=\"{cor}\" fill-opacity=\"0.26\" stroke=\"{cor}\"/>\
             <polyline points=\"104,174 134,174 134,114 272,114 272,174\" fill=\"none\" stroke=\"{grn}\" stroke-width=\"2.5\"/>\
             <polyline points=\"364,174 394,174 394,114 532,114 532,174\" fill=\"none\" stroke=\"{blu}\" stroke-width=\"2.5\"/>\
             <circle cx=\"104\" cy=\"174\" r=\"6\" fill=\"{grn}\"/><circle cx=\"272\" cy=\"174\" r=\"6\" fill=\"{acc}\"/>\
             <circle cx=\"364\" cy=\"174\" r=\"6\" fill=\"{blu}\"/><circle cx=\"532\" cy=\"174\" r=\"6\" fill=\"{acc}\"/>",
            elev = t.bg_elev, bdr = t.border_subtle, cor = t.coral, grn = t.green, blu = t.blue, acc = t.accent
        )),
        "epidemic-seir-spatial" => Some(format!(
            "<rect x=\"120\" y=\"84\" width=\"400\" height=\"180\" fill=\"{elev}\" stroke=\"{bdr}\"/>\
             <circle cx=\"320\" cy=\"174\" r=\"72\" fill=\"{grn}\" fill-opacity=\"0.16\" stroke=\"{grn}\" stroke-width=\"1.8\"/>\
             <circle cx=\"320\" cy=\"174\" r=\"46\" fill=\"{acc}\" fill-opacity=\"0.24\" stroke=\"{acc}\" stroke-width=\"2.2\"/>\
             <circle cx=\"320\" cy=\"174\" r=\"20\" fill=\"{cor}\" fill-opacity=\"0.42\" stroke=\"{cor}\" stroke-width=\"2.2\"/>\
             <rect x=\"148\" y=\"104\" width=\"24\" height=\"24\" fill=\"{blu}\" fill-opacity=\"0.28\" stroke=\"{blu}\"/>\
             <rect x=\"468\" y=\"218\" width=\"24\" height=\"24\" fill=\"{blu}\" fill-opacity=\"0.28\" stroke=\"{blu}\"/>",
            elev = t.bg_elev, bdr = t.border_subtle, grn = t.green, acc = t.accent, cor = t.coral, blu = t.blue
        )),
        "heat-equation-2d" => Some(format!(
            "<rect x=\"120\" y=\"84\" width=\"400\" height=\"180\" fill=\"{elev}\" stroke=\"{bdr}\"/>\
             <rect x=\"164\" y=\"108\" width=\"312\" height=\"132\" fill=\"{blu}\" fill-opacity=\"0.18\" stroke=\"{blu}\" stroke-width=\"1.5\"/>\
             <rect x=\"212\" y=\"128\" width=\"216\" height=\"92\" fill=\"{grn}\" fill-opacity=\"0.24\" stroke=\"{grn}\" stroke-width=\"1.6\"/>\
             <rect x=\"256\" y=\"146\" width=\"128\" height=\"56\" fill=\"{acc}\" fill-opacity=\"0.34\" stroke=\"{acc}\" stroke-width=\"1.8\"/>\
             <rect x=\"292\" y=\"160\" width=\"56\" height=\"28\" fill=\"{cor}\" fill-opacity=\"0.55\" stroke=\"{cor}\" stroke-width=\"2\"/>",
            elev = t.bg_elev, bdr = t.border_subtle, blu = t.blue, grn = t.green, acc = t.accent, cor = t.coral
        )),
        _ => sim_flagship_graphic(slug, t),
    }
}

fn sim_flagship_graphic(slug: &str, t: &Tokens) -> Option<String> {
    match slug {
        "glass-kernel-os" => Some(format!(
            "<polygon points=\"160,126 190,144 190,178 160,196 130,178 130,144\" fill=\"{elev}\" stroke=\"{grn}\" stroke-width=\"2.2\"/>\
             <polygon points=\"320,126 350,144 350,178 320,196 290,178 290,144\" fill=\"{elev}\" stroke=\"{acc}\" stroke-width=\"2.2\"/>\
             <polygon points=\"480,126 510,144 510,178 480,196 450,178 450,144\" fill=\"{elev}\" stroke=\"{blu}\" stroke-width=\"2.2\"/>\
             <line x1=\"190\" y1=\"161\" x2=\"290\" y2=\"161\" stroke=\"{blu}\" stroke-width=\"6\"/>\
             <line x1=\"350\" y1=\"161\" x2=\"450\" y2=\"161\" stroke=\"{acc}\" stroke-width=\"6\"/>\
             <rect x=\"130\" y=\"224\" width=\"380\" height=\"24\" rx=\"4\" fill=\"{elev}\" stroke=\"{bdr}\"/>\
             <rect x=\"134\" y=\"228\" width=\"210\" height=\"16\" rx=\"2\" fill=\"{grn}\"/>",
            elev = t.bg_elev, bdr = t.border_subtle, grn = t.green, acc = t.accent, blu = t.blue
        )),
        "k8s-living-rack" => Some(format!(
            "<ellipse cx=\"320\" cy=\"104\" rx=\"110\" ry=\"20\" fill=\"none\" stroke=\"{acc}\" stroke-width=\"2.2\"/>\
             <circle cx=\"430\" cy=\"104\" r=\"6\" fill=\"{acc}\"/>\
             <rect x=\"96\" y=\"144\" width=\"132\" height=\"118\" rx=\"5\" fill=\"{elev}\" stroke=\"{bdr}\"/>\
             <rect x=\"254\" y=\"144\" width=\"132\" height=\"118\" rx=\"5\" fill=\"{elev}\" stroke=\"{bdr}\"/>\
             <rect x=\"412\" y=\"144\" width=\"132\" height=\"118\" rx=\"5\" fill=\"{elev}\" stroke=\"{cor}\"/>\
             <rect x=\"110\" y=\"216\" width=\"82\" height=\"32\" fill=\"{grn}\"/>\
             <rect x=\"268\" y=\"216\" width=\"82\" height=\"32\" fill=\"{grn}\"/>\
             <rect x=\"268\" y=\"174\" width=\"82\" height=\"32\" fill=\"{blu}\"/>\
             <rect x=\"426\" y=\"216\" width=\"82\" height=\"32\" fill=\"{cor}\"/>",
            elev = t.bg_elev, bdr = t.border_subtle, acc = t.accent, grn = t.green, blu = t.blue, cor = t.coral
        )),
        "llm-gpu-theater" => Some(format!(
            "<rect x=\"96\" y=\"92\" width=\"136\" height=\"172\" rx=\"4\" fill=\"{elev}\" stroke=\"{bdr}\"/>\
             <rect x=\"104\" y=\"196\" width=\"120\" height=\"60\" fill=\"{acc}\"/>\
             <rect x=\"104\" y=\"154\" width=\"120\" height=\"38\" fill=\"{blu}\"/>\
             <rect x=\"104\" y=\"122\" width=\"120\" height=\"28\" fill=\"{grn}\"/>\
             <line x1=\"90\" y1=\"114\" x2=\"238\" y2=\"114\" stroke=\"{cor}\" stroke-width=\"2.2\"/>\
             <polyline points=\"278,244 398,118 536,118\" fill=\"none\" stroke=\"{acc}\" stroke-width=\"2.6\"/>\
             <circle cx=\"344\" cy=\"174\" r=\"8\" fill=\"{blu}\"/>\
             <circle cx=\"482\" cy=\"118\" r=\"8\" fill=\"{grn}\"/>",
            elev = t.bg_elev, bdr = t.border_subtle, acc = t.accent, blu = t.blue, grn = t.green, cor = t.coral
        )),
        _ => None,
    }
}

fn custom_sim_graphic(slug: &str, t: &Tokens) -> Option<String> {
    sim_automata_graphic(slug, t)
        .or_else(|| sim_wave_chaos_graphic(slug, t))
        .or_else(|| sim_path_bio_graphic(slug, t))
        .or_else(|| sim_raymarch_graphic(slug, t))
}

/// A ray whose sphere-tracing steps shrink as it nears the surface.
fn sim_raymarch_graphic(slug: &str, t: &Tokens) -> Option<String> {
    (slug == "raymarch-sdf-3d").then(|| {
        format!(
            "<rect x=\"120\" y=\"84\" width=\"400\" height=\"180\" fill=\"{elev}\" stroke=\"{bdr}\"/>\
             <ellipse cx=\"430\" cy=\"168\" rx=\"58\" ry=\"66\" fill=\"{cor}\" fill-opacity=\"0.3\" stroke=\"{cor}\" stroke-width=\"2.2\"/>\
             <line x1=\"140\" y1=\"174\" x2=\"374\" y2=\"174\" stroke=\"{acc}\" stroke-width=\"2\"/>\
             <circle cx=\"200\" cy=\"174\" r=\"76\" fill=\"none\" stroke=\"{blu}\" stroke-width=\"1.6\"/>\
             <circle cx=\"276\" cy=\"174\" r=\"54\" fill=\"none\" stroke=\"{blu}\" stroke-width=\"1.6\"/>\
             <circle cx=\"330\" cy=\"174\" r=\"28\" fill=\"none\" stroke=\"{grn}\" stroke-width=\"1.8\"/>\
             <circle cx=\"358\" cy=\"174\" r=\"13\" fill=\"none\" stroke=\"{grn}\" stroke-width=\"2\"/>",
            elev = t.bg_elev,
            bdr = t.border_subtle,
            cor = t.coral,
            acc = t.accent,
            blu = t.blue,
            grn = t.green
        )
    })
}

fn sim_graphic(s: &SimulationEntry, t: &Tokens, accent: &str) -> String {
    if let Some(svg) = custom_sim_graphic(&s.slug, t) {
        return svg;
    }
    let h = hash_seed(&s.slug);
    let rx = 140 + (h % 45) as i32;
    let ry = 65 + (h % 25) as i32;
    match s.domain.as_str() {
        "orbital" => format!(
            "<ellipse cx=\"320\" cy=\"175\" rx=\"{rx}\" ry=\"{ry}\" fill=\"none\" stroke=\"{}\" stroke-width=\"1.5\" stroke-dasharray=\"5 4\"/>\
             <ellipse cx=\"320\" cy=\"175\" rx=\"{}\" ry=\"{}\" fill=\"none\" stroke=\"{accent}\" stroke-width=\"2.2\"/>\
             <circle cx=\"320\" cy=\"175\" r=\"16\" fill=\"{accent}\"/>\
             <circle cx=\"{}\" cy=\"175\" r=\"8\" fill=\"{}\"/>\
             <circle cx=\"320\" cy=\"{}\" r=\"6\" fill=\"{}\"/>",
            t.border_subtle,
            rx - 45,
            ry - 18,
            320 + rx - 45,
            t.blue,
            175 - ry,
            t.green
        ),
        "queueing" => format!(
            "<line x1=\"80\" y1=\"245\" x2=\"560\" y2=\"245\" stroke=\"{}\" stroke-width=\"1.5\"/>\
             <rect x=\"110\" y=\"185\" width=\"52\" height=\"60\" fill=\"{}\"/>\
             <rect x=\"190\" y=\"155\" width=\"52\" height=\"90\" fill=\"{}\"/>\
             <rect x=\"270\" y=\"130\" width=\"52\" height=\"115\" fill=\"{accent}\"/>\
             <rect x=\"350\" y=\"100\" width=\"52\" height=\"145\" fill=\"{}\"/>\
             <rect x=\"430\" y=\"165\" width=\"52\" height=\"80\" fill=\"{}\"/>",
            t.border_subtle, t.blue, t.blue, t.coral, t.green
        ),
        _ => sim_tail_graphic(&s.domain, t, accent),
    }
}

fn sim_tail_graphic(family: &str, t: &Tokens, accent: &str) -> String {
    match family {
        "optimization" => format!(
            "<polygon points=\"140,210 220,105 345,125 480,100 510,220 350,235 230,200\" fill=\"none\" stroke=\"{accent}\" stroke-width=\"2.2\"/>\
             <circle cx=\"140\" cy=\"210\" r=\"6\" fill=\"{}\"/><circle cx=\"220\" cy=\"105\" r=\"6\" fill=\"{}\"/>\
             <circle cx=\"345\" cy=\"125\" r=\"6\" fill=\"{}\"/><circle cx=\"480\" cy=\"100\" r=\"6\" fill=\"{}\"/>\
             <circle cx=\"510\" cy=\"220\" r=\"6\" fill=\"{}\"/><circle cx=\"350\" cy=\"235\" r=\"6\" fill=\"{}\"/>",
            t.green, t.blue, t.coral, t.green, t.blue, t.coral
        ),
        "montecarlo" => format!(
            "<rect x=\"190\" y=\"85\" width=\"170\" height=\"170\" fill=\"none\" stroke=\"{}\" stroke-width=\"1.8\"/>\
             <path d=\"M 190 85 A 170 170 0 0 1 360 255\" fill=\"none\" stroke=\"{accent}\" stroke-width=\"2.5\"/>\
             <circle cx=\"230\" cy=\"210\" r=\"5\" fill=\"{}\"/><circle cx=\"275\" cy=\"175\" r=\"5\" fill=\"{}\"/>\
             <circle cx=\"310\" cy=\"220\" r=\"5\" fill=\"{}\"/><circle cx=\"345\" cy=\"110\" r=\"5\" fill=\"{}\"/>\
             <circle cx=\"430\" cy=\"130\" r=\"5\" fill=\"{}\"/><polyline fill=\"none\" stroke=\"{}\" stroke-width=\"2\" points=\"400,230 440,185 480,160 540,115\"/>",
            t.border_subtle, t.green, t.green, t.green, t.coral, t.blue, t.blue
        ),
        "dynamical" => format!(
            "<path d=\"M 90 235 C 180 95, 290 95, 380 185 S 510 245, 560 110\" fill=\"none\" stroke=\"{accent}\" stroke-width=\"2.5\"/>\
             <path d=\"M 90 120 C 190 245, 310 235, 400 140 S 510 100, 560 220\" fill=\"none\" stroke=\"{}\" stroke-width=\"2\"/>",
            t.coral
        ),
        _ => format!(
            "<rect x=\"90\" y=\"90\" width=\"460\" height=\"155\" rx=\"6\" fill=\"{}\" stroke=\"{}\"/>\
             <line x1=\"90\" y1=\"120\" x2=\"550\" y2=\"120\" stroke=\"{}\"/>\
             <circle cx=\"112\" cy=\"105\" r=\"5\" fill=\"{}\"/>\
             <circle cx=\"130\" cy=\"105\" r=\"5\" fill=\"{accent}\"/>\
             <circle cx=\"148\" cy=\"105\" r=\"5\" fill=\"{}\"/>\
             <rect x=\"115\" y=\"142\" width=\"180\" height=\"12\" rx=\"2\" fill=\"{accent}\"/>\
             <rect x=\"115\" y=\"168\" width=\"280\" height=\"10\" rx=\"2\" fill=\"{}\"/>\
             <rect x=\"115\" y=\"192\" width=\"220\" height=\"10\" rx=\"2\" fill=\"{}\"/>",
            t.bg_elev, t.border_subtle, t.border_subtle, t.coral, t.green, t.blue, t.text_muted
        ),
    }
}

fn wrap_poster(t: &Tokens, badge: &str, title: &str, footer: &str, body: &str) -> String {
    let badge_esc = escape_text(badge);
    let title_esc = escape_text(title);
    let footer_esc = escape_text(footer);
    format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 640 360\" width=\"640\" height=\"360\" role=\"img\">\
         <rect width=\"640\" height=\"360\" fill=\"{bg}\"/>\
         <rect x=\"16\" y=\"16\" width=\"608\" height=\"328\" rx=\"8\" fill=\"{surf}\" stroke=\"{bdr}\" stroke-width=\"1.5\"/>\
         <text x=\"36\" y=\"50\" fill=\"{acc}\" font-family=\"monospace\" font-size=\"13\" font-weight=\"700\">{badge_esc}</text>\
         <text x=\"36\" y=\"312\" fill=\"{pri}\" font-family=\"monospace\" font-size=\"16\" font-weight=\"700\">{title_esc}</text>\
         <text x=\"36\" y=\"332\" fill=\"{mut}\" font-family=\"monospace\" font-size=\"12\">{footer_esc}</text>\
         {body}\
         </svg>\n",
        bg = t.bg_ground,
        surf = t.bg_surface,
        bdr = t.border_subtle,
        acc = t.accent,
        pri = t.text_primary,
        mut = t.text_muted,
    )
}

/// Generate a deterministic SVG poster for a `.apr` model (`<= 4,000 B`).
pub fn model_poster(m: &ModelEntry, t: &Tokens) -> String {
    let accent = family_color(&m.family, t);
    let body = model_graphic(m, t, accent);
    let badge = format!("{} // {}", m.model_id, m.format.to_ascii_uppercase());
    let footer = format!("family: {} | params: {}", m.family, m.params);
    wrap_poster(t, &badge, &m.title, &footer, &body)
}

/// Generate a deterministic SVG poster for a simulation (`<= 4,000 B`).
pub fn sim_poster(s: &SimulationEntry, t: &Tokens) -> String {
    let accent = family_color(&s.domain, t);
    let body = sim_graphic(s, t, accent);
    let badge = format!("{} // {}", s.experiment_id, s.bundle.to_ascii_uppercase());
    let footer = format!("domain: {} | seed: {}", s.domain, s.seed);
    wrap_poster(t, &badge, &s.title, &footer, &body)
}

/// Generate a deterministic Before -> Contract -> Receipt SVG carousel card (`<= 4,000 B`).
pub fn solution_poster(s: &SolutionEntry, receipt_sha: &str, t: &Tokens) -> String {
    let accent = match s.tool.as_str() {
        "bashrs" | "forjar" => &t.accent,
        "pmat" | "aprender-contracts" => &t.green,
        _ => &t.blue,
    };
    let short_sha: String = receipt_sha.chars().take(16).collect();
    let delta = escape_text(&s.benchmark_delta);
    let body = format!(
        "<rect x=\"48\" y=\"76\" width=\"164\" height=\"140\" rx=\"6\" fill=\"{}\" stroke=\"{}\"/>\
         <rect x=\"238\" y=\"76\" width=\"164\" height=\"140\" rx=\"6\" fill=\"{}\" stroke=\"{accent}\"/>\
         <rect x=\"428\" y=\"76\" width=\"164\" height=\"140\" rx=\"6\" fill=\"{}\" stroke=\"{}\"/>\
         <text x=\"62\" y=\"100\" fill=\"{}\" font-family=\"monospace\" font-size=\"11\" font-weight=\"700\">BEFORE (FAIL)</text>\
         <text x=\"252\" y=\"100\" fill=\"{accent}\" font-family=\"monospace\" font-size=\"11\" font-weight=\"700\">CONTRACT</text>\
         <text x=\"442\" y=\"100\" fill=\"{}\" font-family=\"monospace\" font-size=\"11\" font-weight=\"700\">RECEIPT PASS</text>\
         <rect x=\"62\" y=\"118\" width=\"126\" height=\"8\" rx=\"2\" fill=\"{}\"/>\
         <rect x=\"252\" y=\"118\" width=\"126\" height=\"8\" rx=\"2\" fill=\"{}\"/>\
         <rect x=\"442\" y=\"118\" width=\"126\" height=\"8\" rx=\"2\" fill=\"{}\"/>\
         <rect x=\"48\" y=\"232\" width=\"544\" height=\"40\" rx=\"6\" fill=\"{}\" stroke=\"{accent}\"/>\
         <text x=\"64\" y=\"257\" fill=\"{}\" font-family=\"monospace\" font-size=\"12\" font-weight=\"700\">{delta}</text>",
        t.bg_elev,
        t.coral,
        t.bg_elev,
        t.bg_elev,
        t.green,
        t.coral,
        t.green,
        t.coral,
        t.blue,
        t.green,
        t.bg_elev,
        t.text_primary
    );
    let badge = format!("{} // {}", s.solution_id, s.tool.to_ascii_uppercase());
    let footer = format!("{} | sha256:{}", s.receipt_version, short_sha);
    wrap_poster(t, &badge, &s.title, &footer, &body)
}

/// Generate a deterministic SVG poster for a mathematical breakthrough (`<= 4,000 B`).
pub fn math_poster(m: &MathEntry, t: &Tokens) -> String {
    let body = match m.slug.as_str() {
        "e8-sphere-packing" => format!(
            "<circle cx=\"320\" cy=\"175\" r=\"96\" fill=\"none\" stroke=\"{}\" stroke-width=\"1.5\" stroke-dasharray=\"5 4\"/>\
             <circle cx=\"320\" cy=\"175\" r=\"68\" fill=\"none\" stroke=\"{}\" stroke-width=\"2\"/>\
             <circle cx=\"320\" cy=\"175\" r=\"40\" fill=\"none\" stroke=\"{}\" stroke-width=\"2\"/>\
             <circle cx=\"320\" cy=\"107\" r=\"6\" fill=\"{}\"/><circle cx=\"388\" cy=\"175\" r=\"6\" fill=\"{}\"/>\
             <circle cx=\"320\" cy=\"243\" r=\"6\" fill=\"{}\"/><circle cx=\"252\" cy=\"175\" r=\"6\" fill=\"{}\"/>\
             <circle cx=\"320\" cy=\"175\" r=\"9\" fill=\"{}\"/>",
            t.border_subtle, t.blue, t.green, t.accent, t.blue, t.accent, t.green, t.accent
        ),
        "alphatensor-4x4" => format!(
            "<rect x=\"96\" y=\"92\" width=\"96\" height=\"96\" rx=\"4\" fill=\"{}\" stroke=\"{}\"/>\
             <rect x=\"448\" y=\"92\" width=\"96\" height=\"96\" rx=\"4\" fill=\"{}\" stroke=\"{}\"/>\
             <circle cx=\"320\" cy=\"172\" r=\"48\" fill=\"none\" stroke=\"{}\" stroke-width=\"2\"/>\
             <line x1=\"192\" y1=\"140\" x2=\"272\" y2=\"172\" stroke=\"{}\" stroke-width=\"2\"/>\
             <line x1=\"448\" y1=\"140\" x2=\"368\" y2=\"172\" stroke=\"{}\" stroke-width=\"2\"/>\
             <circle cx=\"320\" cy=\"172\" r=\"10\" fill=\"{}\"/>",
            t.bg_elev, t.accent, t.bg_elev, t.blue, t.green, t.accent, t.blue, t.coral
        ),
        "diffusion-sde-ot" => format!(
            "<path d=\"M 110 235 C 220 220, 380 120, 530 110\" fill=\"none\" stroke=\"{}\" stroke-width=\"2.5\"/>\
             <line x1=\"110\" y1=\"235\" x2=\"530\" y2=\"110\" stroke=\"{}\" stroke-width=\"2.2\" stroke-dasharray=\"6 4\"/>\
             <path d=\"M 110 125 C 250 185, 390 215, 530 225\" fill=\"none\" stroke=\"{}\" stroke-width=\"2\"/>\
             <circle cx=\"110\" cy=\"235\" r=\"7\" fill=\"{}\"/><circle cx=\"530\" cy=\"110\" r=\"7\" fill=\"{}\"/>",
            t.accent, t.green, t.blue, t.green, t.accent
        ),
        _ => format!(
            "<polygon points=\"160,110 235,88 280,145 250,215 170,225 130,165\" fill=\"{}\" stroke=\"{}\" stroke-width=\"2\"/>\
             <polygon points=\"280,145 360,115 415,170 375,235 295,230 250,215\" fill=\"{}\" stroke=\"{}\" stroke-width=\"2\"/>\
             <polygon points=\"415,170 495,120 535,180 485,240 405,235\" fill=\"{}\" stroke=\"{}\" stroke-width=\"2\"/>\
             <circle cx=\"320\" cy=\"165\" r=\"8\" fill=\"{}\"/>",
            t.bg_elev, t.accent, t.bg_elev, t.blue, t.bg_elev, t.green, t.accent
        ),
    };
    let badge = format!("{} // FORMAL PROOF + WASM", m.math_id);
    let footer = format!("preset: {} | seed: {}", m.preset, m.seed);
    wrap_poster(t, &badge, &m.title, &footer, &body)
}

/// Generate a deterministic SVG poster for a verified cheat sheet (`<= 4,000 B`).
pub fn cheatsheet_poster(s: &CheatSheetEntry, receipt_sha: &str, t: &Tokens) -> String {
    let accent = match s.category.as_str() {
        "claude-code" => &t.accent,
        "dbc" => &t.green,
        _ => &t.blue,
    };
    let short_sha: String = receipt_sha.chars().take(16).collect();
    let body = format!(
        "<rect x=\"64\" y=\"78\" width=\"156\" height=\"184\" rx=\"6\" fill=\"{}\" stroke=\"{accent}\"/>\
         <rect x=\"242\" y=\"78\" width=\"156\" height=\"184\" rx=\"6\" fill=\"{}\" stroke=\"{}\"/>\
         <rect x=\"420\" y=\"78\" width=\"156\" height=\"184\" rx=\"6\" fill=\"{}\" stroke=\"{}\"/>\
         <rect x=\"80\" y=\"100\" width=\"96\" height=\"10\" rx=\"2\" fill=\"{accent}\"/>\
         <rect x=\"80\" y=\"124\" width=\"124\" height=\"8\" rx=\"2\" fill=\"{}\"/>\
         <rect x=\"80\" y=\"144\" width=\"112\" height=\"8\" rx=\"2\" fill=\"{}\"/>\
         <rect x=\"258\" y=\"100\" width=\"96\" height=\"10\" rx=\"2\" fill=\"{}\"/>\
         <rect x=\"258\" y=\"124\" width=\"124\" height=\"8\" rx=\"2\" fill=\"{}\"/>\
         <rect x=\"436\" y=\"100\" width=\"96\" height=\"10\" rx=\"2\" fill=\"{}\"/>\
         <rect x=\"436\" y=\"124\" width=\"124\" height=\"8\" rx=\"2\" fill=\"{}\"/>\
         <circle cx=\"548\" cy=\"232\" r=\"12\" fill=\"{}\"/>",
        t.bg_elev,
        t.bg_elev,
        t.border_subtle,
        t.bg_elev,
        t.green,
        t.text_muted,
        t.text_secondary,
        t.blue,
        t.text_muted,
        t.green,
        t.text_secondary,
        t.green
    );
    let badge = format!("{} // {}", s.sheet_id, s.category.to_ascii_uppercase());
    let footer = format!("{} | sha256:{}", s.receipt_version, short_sha);
    wrap_poster(t, &badge, &s.title, &footer, &body)
}

fn early_arcade_graphic(preset: &str, t: &Tokens) -> Option<String> {
    match preset {
        "pong" => Some(format!(
            "<line x1=\"320\" y1=\"80\" x2=\"320\" y2=\"276\" stroke=\"{bdr}\" stroke-dasharray=\"6 6\"/>\
             <rect x=\"84\" y=\"122\" width=\"12\" height=\"64\" fill=\"{acc}\"/>\
             <rect x=\"544\" y=\"158\" width=\"12\" height=\"64\" fill=\"{grn}\"/>\
             <polyline points=\"96,154 320,104 544,190\" fill=\"none\" stroke=\"{blu}\" stroke-width=\"1.5\" stroke-dasharray=\"4 4\"/>\
             <circle cx=\"384\" cy=\"130\" r=\"7\" fill=\"{acc}\"/>",
            bdr = t.border_subtle,
            acc = t.accent,
            grn = t.green,
            blu = t.blue
        )),
        "breakout" => Some(format!(
            "<rect x=\"80\" y=\"92\" width=\"76\" height=\"16\" fill=\"{cor}\"/>\
             <rect x=\"164\" y=\"92\" width=\"76\" height=\"16\" fill=\"{cor}\"/>\
             <rect x=\"332\" y=\"92\" width=\"76\" height=\"16\" fill=\"{acc}\"/>\
             <rect x=\"416\" y=\"92\" width=\"76\" height=\"16\" fill=\"{acc}\"/>\
             <rect x=\"80\" y=\"116\" width=\"76\" height=\"16\" fill=\"{grn}\"/>\
             <rect x=\"248\" y=\"116\" width=\"76\" height=\"16\" fill=\"{blu}\"/>\
             <rect x=\"416\" y=\"116\" width=\"76\" height=\"16\" fill=\"{grn}\"/>\
             <rect x=\"264\" y=\"254\" width=\"112\" height=\"10\" rx=\"3\" fill=\"{acc}\"/>\
             <circle cx=\"294\" cy=\"178\" r=\"6\" fill=\"{pri}\"/>",
            cor = t.coral,
            acc = t.accent,
            grn = t.green,
            blu = t.blue,
            pri = t.text_primary
        )),
        "lunar_lander" => Some(format!(
            "<polyline points=\"54,248 140,224 210,248 390,248 470,214 586,242\" fill=\"none\" stroke=\"{acc}\" stroke-width=\"2\"/>\
             <line x1=\"244\" y1=\"248\" x2=\"356\" y2=\"248\" stroke=\"{grn}\" stroke-width=\"4\"/>\
             <polygon points=\"300,126 286,162 314,162\" fill=\"none\" stroke=\"{pri}\" stroke-width=\"2.5\"/>\
             <polyline points=\"292,164 300,192 308,164\" fill=\"none\" stroke=\"{cor}\" stroke-width=\"2\"/>",
            acc = t.accent,
            grn = t.green,
            pri = t.text_primary,
            cor = t.coral
        )),
        "asteroids" => Some(format!(
            "<polygon points=\"146,110 186,120 198,154 162,174 128,152\" fill=\"none\" stroke=\"{acc}\" stroke-width=\"2\"/>\
             <polygon points=\"466,112 518,128 504,178 450,164\" fill=\"none\" stroke=\"{blu}\" stroke-width=\"2\"/>\
             <polygon points=\"430,214 456,222 446,246 418,238\" fill=\"none\" stroke=\"{cor}\" stroke-width=\"2\"/>\
             <polygon points=\"320,164 308,194 320,188 332,194\" fill=\"none\" stroke=\"{grn}\" stroke-width=\"2.5\"/>\
             <circle cx=\"320\" cy=\"138\" r=\"3\" fill=\"{pri}\"/>",
            acc = t.accent,
            blu = t.blue,
            cor = t.coral,
            grn = t.green,
            pri = t.text_primary
        )),
        _ => None,
    }
}

fn classic_raster_graphic(preset: &str, t: &Tokens) -> Option<String> {
    match preset {
        "space_invaders" => Some(format!(
            "<rect x=\"118\" y=\"96\" width=\"24\" height=\"16\" fill=\"{cor}\"/>\
             <rect x=\"178\" y=\"96\" width=\"24\" height=\"16\" fill=\"{cor}\"/>\
             <rect x=\"238\" y=\"96\" width=\"24\" height=\"16\" fill=\"{cor}\"/>\
             <rect x=\"298\" y=\"96\" width=\"24\" height=\"16\" fill=\"{acc}\"/>\
             <rect x=\"358\" y=\"96\" width=\"24\" height=\"16\" fill=\"{acc}\"/>\
             <rect x=\"148\" y=\"130\" width=\"24\" height=\"16\" fill=\"{blu}\"/>\
             <rect x=\"208\" y=\"130\" width=\"24\" height=\"16\" fill=\"{blu}\"/>\
             <rect x=\"328\" y=\"130\" width=\"24\" height=\"16\" fill=\"{blu}\"/>\
             <rect x=\"164\" y=\"218\" width=\"48\" height=\"16\" fill=\"{grn}\"/>\
             <rect x=\"428\" y=\"218\" width=\"48\" height=\"16\" fill=\"{grn}\"/>\
             <rect x=\"296\" y=\"252\" width=\"48\" height=\"12\" fill=\"{acc}\"/>",
            cor = t.coral,
            acc = t.accent,
            blu = t.blue,
            grn = t.green
        )),
        "snake" => Some(format!(
            "<polyline points=\"128,176 224,176 224,128 368,128 368,208 432,208\" fill=\"none\" stroke=\"{grn}\" stroke-width=\"16\" stroke-linecap=\"square\" stroke-linejoin=\"miter\"/>\
             <rect x=\"424\" y=\"200\" width=\"18\" height=\"18\" fill=\"{acc}\"/>\
             <circle cx=\"512\" cy=\"144\" r=\"9\" fill=\"{cor}\"/>",
            grn = t.green,
            acc = t.accent,
            cor = t.coral
        )),
        "frogger_2d" => Some(format!(
            "<rect x=\"120\" y=\"68\" width=\"400\" height=\"24\" rx=\"4\" fill=\"{grn}\" fill-opacity=\"0.28\" stroke=\"{grn}\" stroke-width=\"1.5\"/>\
             <circle cx=\"200\" cy=\"80\" r=\"7\" fill=\"{grn}\"/><circle cx=\"320\" cy=\"80\" r=\"7\" fill=\"{grn}\"/><circle cx=\"440\" cy=\"80\" r=\"7\" fill=\"{grn}\"/>\
             <rect x=\"144\" y=\"104\" width=\"84\" height=\"18\" rx=\"4\" fill=\"{acc}\" fill-opacity=\"0.85\"/>\
             <rect x=\"352\" y=\"104\" width=\"96\" height=\"18\" rx=\"4\" fill=\"{acc}\" fill-opacity=\"0.85\"/>\
             <rect x=\"216\" y=\"132\" width=\"104\" height=\"18\" rx=\"4\" fill=\"{acc}\" fill-opacity=\"0.65\"/>\
             <rect x=\"120\" y=\"162\" width=\"400\" height=\"20\" rx=\"3\" fill=\"{grn}\" fill-opacity=\"0.22\" stroke=\"{grn}\" stroke-width=\"1\"/>\
             <line x1=\"130\" y1=\"220\" x2=\"510\" y2=\"220\" stroke=\"{acc}\" stroke-width=\"1.5\" stroke-dasharray=\"12 10\" stroke-opacity=\"0.45\"/>\
             <rect x=\"162\" y=\"192\" width=\"54\" height=\"18\" rx=\"4\" fill=\"{cor}\"/>\
             <rect x=\"388\" y=\"192\" width=\"58\" height=\"18\" rx=\"4\" fill=\"{cor}\"/>\
             <rect x=\"244\" y=\"228\" width=\"62\" height=\"18\" rx=\"4\" fill=\"{cor}\" fill-opacity=\"0.85\"/>\
             <rect x=\"310\" y=\"256\" width=\"20\" height=\"20\" rx=\"5\" fill=\"{grn}\" stroke=\"{acc}\" stroke-width=\"2\"/>",
            grn = t.green,
            acc = t.accent,
            cor = t.coral
        )),
        "minesweeper_2d" => Some(format!(
            "<rect x=\"222\" y=\"78\" width=\"196\" height=\"196\" rx=\"6\" fill=\"{elev}\" stroke=\"{bdr}\" stroke-width=\"2\"/>\
             <rect x=\"232\" y=\"88\" width=\"54\" height=\"54\" rx=\"4\" fill=\"{bdr}\" fill-opacity=\"0.4\" stroke=\"{bdr}\"/>\
             <rect x=\"293\" y=\"88\" width=\"54\" height=\"54\" rx=\"4\" fill=\"{blu}\" fill-opacity=\"0.20\" stroke=\"{blu}\"/>\
             <rect x=\"354\" y=\"88\" width=\"54\" height=\"54\" rx=\"4\" fill=\"{grn}\" fill-opacity=\"0.20\" stroke=\"{grn}\"/>\
             <rect x=\"232\" y=\"149\" width=\"54\" height=\"54\" rx=\"4\" fill=\"{acc}\" fill-opacity=\"0.22\" stroke=\"{acc}\" stroke-width=\"2\"/>\
             <rect x=\"293\" y=\"149\" width=\"54\" height=\"54\" rx=\"4\" fill=\"{bdr}\" fill-opacity=\"0.4\" stroke=\"{bdr}\"/>\
             <rect x=\"354\" y=\"149\" width=\"54\" height=\"54\" rx=\"4\" fill=\"{cor}\" fill-opacity=\"0.24\" stroke=\"{cor}\"/>\
             <text x=\"320\" y=\"122\" text-anchor=\"middle\" fill=\"{blu}\" font-family=\"monospace\" font-size=\"22\" font-weight=\"700\">1</text>\
             <text x=\"381\" y=\"122\" text-anchor=\"middle\" fill=\"{grn}\" font-family=\"monospace\" font-size=\"22\" font-weight=\"700\">2</text>\
             <polygon points=\"373,190 373,162 394,172 373,180\" fill=\"{cor}\"/>",
            elev = t.bg_elev,
            bdr = t.border_subtle,
            blu = t.blue,
            grn = t.green,
            acc = t.accent,
            cor = t.coral
        )),
        _ => None,
    }
}

fn mid_arcade_graphic(preset: &str, t: &Tokens) -> Option<String> {
    match preset {
        "pac_maze_2d" => Some(format!(
            "<rect x=\"96\" y=\"96\" width=\"448\" height=\"164\" fill=\"none\" stroke=\"{blu}\" stroke-width=\"2\"/>\
             <rect x=\"144\" y=\"132\" width=\"84\" height=\"26\" fill=\"{blu}\" fill-opacity=\"0.22\" stroke=\"{blu}\" stroke-width=\"1.5\"/>\
             <rect x=\"412\" y=\"132\" width=\"84\" height=\"26\" fill=\"{blu}\" fill-opacity=\"0.22\" stroke=\"{blu}\" stroke-width=\"1.5\"/>\
             <rect x=\"272\" y=\"168\" width=\"96\" height=\"42\" fill=\"{blu}\" fill-opacity=\"0.22\" stroke=\"{blu}\" stroke-width=\"1.5\"/>\
             <circle cx=\"124\" cy=\"118\" r=\"6\" fill=\"{acc}\"/><circle cx=\"516\" cy=\"118\" r=\"6\" fill=\"{acc}\"/>\
             <circle cx=\"200\" cy=\"118\" r=\"3\" fill=\"{pri}\"/><circle cx=\"260\" cy=\"118\" r=\"3\" fill=\"{pri}\"/><circle cx=\"380\" cy=\"118\" r=\"3\" fill=\"{pri}\"/>\
             <circle cx=\"220\" cy=\"226\" r=\"11\" fill=\"{acc}\"/><circle cx=\"340\" cy=\"226\" r=\"10\" fill=\"{cor}\"/><circle cx=\"420\" cy=\"226\" r=\"10\" fill=\"{grn}\"/>",
            blu = t.blue,
            acc = t.accent,
            pri = t.text_primary,
            cor = t.coral,
            grn = t.green
        )),
        "missile_command_2d" => Some(format!(
            "<line x1=\"74\" y1=\"256\" x2=\"566\" y2=\"256\" stroke=\"{acc}\" stroke-width=\"2\"/>\
             <rect x=\"144\" y=\"238\" width=\"34\" height=\"18\" fill=\"{blu}\"/><rect x=\"212\" y=\"238\" width=\"34\" height=\"18\" fill=\"{blu}\"/>\
             <rect x=\"394\" y=\"238\" width=\"34\" height=\"18\" fill=\"{blu}\"/><rect x=\"462\" y=\"238\" width=\"34\" height=\"18\" fill=\"{blu}\"/>\
             <polygon points=\"304,256 320,236 336,256\" fill=\"{grn}\"/>\
             <line x1=\"140\" y1=\"90\" x2=\"260\" y2=\"168\" stroke=\"{cor}\" stroke-width=\"2\"/>\
             <line x1=\"490\" y1=\"90\" x2=\"428\" y2=\"218\" stroke=\"{cor}\" stroke-width=\"2\"/>\
             <line x1=\"320\" y1=\"236\" x2=\"260\" y2=\"168\" stroke=\"{grn}\" stroke-width=\"2\"/>\
             <circle cx=\"260\" cy=\"168\" r=\"28\" fill=\"{acc}\" fill-opacity=\"0.28\" stroke=\"{acc}\" stroke-width=\"2\"/>",
            acc = t.accent,
            blu = t.blue,
            grn = t.green,
            cor = t.coral
        )),
        "centipede_2d" => Some(format!(
            "<polyline points=\"150,110 180,110 210,110 240,110 240,140 270,140 300,140 330,140\" fill=\"none\" stroke=\"{grn}\" stroke-width=\"4\"/>\
             <circle cx=\"150\" cy=\"110\" r=\"10\" fill=\"{acc}\"/><circle cx=\"180\" cy=\"110\" r=\"8\" fill=\"{grn}\"/><circle cx=\"210\" cy=\"110\" r=\"8\" fill=\"{grn}\"/><circle cx=\"240\" cy=\"110\" r=\"8\" fill=\"{grn}\"/>\
             <circle cx=\"240\" cy=\"140\" r=\"8\" fill=\"{grn}\"/><circle cx=\"270\" cy=\"140\" r=\"8\" fill=\"{grn}\"/><circle cx=\"300\" cy=\"140\" r=\"8\" fill=\"{grn}\"/><circle cx=\"330\" cy=\"140\" r=\"8\" fill=\"{grn}\"/>\
             <circle cx=\"390\" cy=\"170\" r=\"9\" fill=\"{cor}\"/><circle cx=\"210\" cy=\"192\" r=\"9\" fill=\"{acc}\" fill-opacity=\"0.6\"/><circle cx=\"450\" cy=\"130\" r=\"9\" fill=\"{blu}\" fill-opacity=\"0.6\"/>\
             <line x1=\"315\" y1=\"248\" x2=\"315\" y2=\"188\" stroke=\"{acc}\" stroke-width=\"3\"/>\
             <polygon points=\"303,268 315,246 327,268\" fill=\"{blu}\"/>",
            acc = t.accent,
            grn = t.green,
            cor = t.coral,
            blu = t.blue
        )),
        "flappy_physics_2d" => Some(format!(
            "<rect x=\"256\" y=\"76\" width=\"42\" height=\"64\" fill=\"{grn}\" fill-opacity=\"0.28\" stroke=\"{grn}\" stroke-width=\"2\"/>\
             <rect x=\"256\" y=\"214\" width=\"42\" height=\"64\" fill=\"{grn}\" fill-opacity=\"0.28\" stroke=\"{grn}\" stroke-width=\"2\"/>\
             <rect x=\"418\" y=\"76\" width=\"42\" height=\"86\" fill=\"{grn}\" fill-opacity=\"0.28\" stroke=\"{grn}\" stroke-width=\"2\"/>\
             <rect x=\"418\" y=\"236\" width=\"42\" height=\"42\" fill=\"{grn}\" fill-opacity=\"0.28\" stroke=\"{grn}\" stroke-width=\"2\"/>\
             <path d=\"M 110 212 Q 160 150 214 180 T 350 198\" fill=\"none\" stroke=\"{blu}\" stroke-width=\"2\" stroke-dasharray=\"5 4\"/>\
             <circle cx=\"184\" cy=\"168\" r=\"11\" fill=\"{acc}\" stroke=\"{pri}\" stroke-width=\"1.5\"/>\
             <polygon points=\"194,165 204,168 194,171\" fill=\"{pri}\"/>",
            grn = t.green,
            blu = t.blue,
            acc = t.accent,
            pri = t.text_primary
        )),
        _ => None,
    }
}

fn late_arcade_graphic(preset: &str, t: &Tokens) -> Option<String> {
    match preset {
        "tower_defense_2d" => Some(format!(
            "<polyline points=\"110,178 214,178 214,118 426,118 426,198 530,198\" fill=\"none\" stroke=\"{grn}\" stroke-width=\"3\"/>\
             <rect x=\"156\" y=\"132\" width=\"34\" height=\"34\" rx=\"4\" fill=\"{blu}\" fill-opacity=\"0.28\" stroke=\"{blu}\" stroke-width=\"2\"/>\
             <rect x=\"302\" y=\"146\" width=\"34\" height=\"34\" rx=\"4\" fill=\"{acc}\" fill-opacity=\"0.28\" stroke=\"{acc}\" stroke-width=\"2\"/>\
             <circle cx=\"173\" cy=\"149\" r=\"8\" fill=\"{blu}\"/><circle cx=\"319\" cy=\"163\" r=\"8\" fill=\"{acc}\"/>\
             <circle cx=\"110\" cy=\"178\" r=\"7\" fill=\"{grn}\"/><circle cx=\"530\" cy=\"198\" r=\"7\" fill=\"{acc}\"/>\
             <circle cx=\"264\" cy=\"118\" r=\"7\" fill=\"{cor}\"/>",
            grn = t.green,
            blu = t.blue,
            acc = t.accent,
            cor = t.coral
        )),
        "pinball_2d" => Some(format!(
            "<rect x=\"214\" y=\"78\" width=\"212\" height=\"196\" rx=\"10\" fill=\"none\" stroke=\"{blu}\" stroke-width=\"2\"/>\
             <circle cx=\"278\" cy=\"132\" r=\"16\" fill=\"{acc}\" fill-opacity=\"0.28\" stroke=\"{acc}\" stroke-width=\"2.2\"/>\
             <circle cx=\"354\" cy=\"132\" r=\"16\" fill=\"{acc}\" fill-opacity=\"0.28\" stroke=\"{acc}\" stroke-width=\"2.2\"/>\
             <circle cx=\"316\" cy=\"178\" r=\"16\" fill=\"{cor}\" fill-opacity=\"0.28\" stroke=\"{cor}\" stroke-width=\"2.2\"/>\
             <line x1=\"244\" y1=\"238\" x2=\"298\" y2=\"256\" stroke=\"{grn}\" stroke-width=\"6\" stroke-linecap=\"round\"/>\
             <line x1=\"388\" y1=\"238\" x2=\"334\" y2=\"256\" stroke=\"{grn}\" stroke-width=\"6\" stroke-linecap=\"round\"/>\
             <circle cx=\"342\" cy=\"212\" r=\"7\" fill=\"{pri}\"/>",
            blu = t.blue,
            acc = t.accent,
            cor = t.coral,
            grn = t.green,
            pri = t.text_primary
        )),
        "heat_runner_2d" => Some(format!(
            "<rect x=\"128\" y=\"84\" width=\"384\" height=\"184\" fill=\"none\" stroke=\"{blu}\" stroke-width=\"2\"/>\
             <circle cx=\"300\" cy=\"176\" r=\"66\" fill=\"{cor}\" fill-opacity=\"0.18\"/>\
             <circle cx=\"300\" cy=\"176\" r=\"38\" fill=\"{acc}\" fill-opacity=\"0.30\"/>\
             <circle cx=\"300\" cy=\"176\" r=\"8\" fill=\"none\" stroke=\"{acc}\" stroke-width=\"3\"/>\
             <rect x=\"380\" y=\"196\" width=\"12\" height=\"12\" fill=\"{grn}\"/>\
             <rect x=\"166\" y=\"170\" width=\"16\" height=\"16\" fill=\"none\" stroke=\"{pri}\" stroke-width=\"3\"/>\
             <rect x=\"456\" y=\"150\" width=\"16\" height=\"16\" fill=\"none\" stroke=\"{grn}\" stroke-width=\"3\"/>",
            blu = t.blue,
            cor = t.coral,
            acc = t.accent,
            grn = t.green,
            pri = t.text_primary
        )),
        _ => None,
    }
}

/// Plumbline Survey: a rectangular conduit, an off-centre aperture and the probe's plumb mark.
fn conduit_graphic(preset: &str, t: &Tokens) -> Option<String> {
    (preset == "tunnel_runner_3d").then(|| {
        format!(
            "<path d=\"M 70 80 L 250 148 M 570 80 L 390 148 M 70 276 L 250 208 M 570 276 L 390 208\" stroke=\"{blu}\" stroke-width=\"1.5\"/>\
             <path d=\"M 70 80 H 570 V 276 H 70 Z M 160 114 H 480 V 242 H 160 Z\" fill=\"none\" stroke=\"{bdr}\" stroke-width=\"2\"/>\
             <path fill-rule=\"evenodd\" d=\"M 205 131 H 435 V 225 H 205 Z M 330 148 V 200 H 400 V 148 Z\" fill=\"{elev}\" stroke=\"{acc}\" stroke-width=\"2.2\"/>\
             <rect x=\"350\" y=\"160\" width=\"30\" height=\"28\" fill=\"none\" stroke=\"{grn}\" stroke-width=\"2\"/>\
             <polygon points=\"262,236 318,236 332,270 248,270\" fill=\"none\" stroke=\"{pri}\" stroke-width=\"2\"/>\
             <path d=\"M 262 236 L 290 218 L 318 236 M 248 270 L 290 218 L 332 270\" fill=\"none\" stroke=\"{pri}\" stroke-width=\"1.4\"/>",
            blu = t.blue,
            bdr = t.border_subtle,
            elev = t.bg_elev,
            acc = t.accent,
            grn = t.green,
            pri = t.text_primary
        )
    })
}

fn game_graphic(g: &GameEntry, t: &Tokens) -> String {
    let mut b = format!(
        "<rect x=\"54\" y=\"72\" width=\"532\" height=\"212\" rx=\"4\" fill=\"{}\" stroke=\"{}\"/>",
        t.bg_ground, t.border_subtle
    );
    let extra = if let Some(svg) = early_arcade_graphic(&g.preset, t)
        .or_else(|| classic_raster_graphic(&g.preset, t))
        .or_else(|| mid_arcade_graphic(&g.preset, t))
        .or_else(|| late_arcade_graphic(&g.preset, t))
        .or_else(|| conduit_graphic(&g.preset, t))
    {
        svg
    } else {
        match g.preset.as_str() {
        "galaga_2d" => format!(
            "<polygon points=\"230,96 242,108 236,116 224,116 218,108\" fill=\"{grn}\"/>\
             <polygon points=\"290,96 302,108 296,116 284,116 278,108\" fill=\"{grn}\"/>\
             <polygon points=\"350,96 362,108 356,116 344,116 338,108\" fill=\"{grn}\"/>\
             <polygon points=\"410,96 422,108 416,116 404,116 398,108\" fill=\"{grn}\"/>\
             <path d=\"M 230 116 C 140 165 440 240 230 116\" fill=\"none\" stroke=\"{blu}\" stroke-width=\"1.8\" stroke-dasharray=\"5 4\"/>\
             <polygon points=\"368,184 380,196 374,204 362,204 356,196\" fill=\"{cor}\"/>\
             <line x1=\"320\" y1=\"244\" x2=\"320\" y2=\"182\" stroke=\"{acc}\" stroke-width=\"3\"/>\
             <polygon points=\"320,248 334,270 324,264 316,264 306,270\" fill=\"{blu}\" stroke=\"{pri}\" stroke-width=\"1.2\"/>",
            grn = t.green,
            blu = t.blue,
            cor = t.coral,
            acc = t.accent,
            pri = t.text_primary
        ),
        "grid_2048" => format!(
            "<rect x=\"222\" y=\"78\" width=\"196\" height=\"196\" rx=\"6\" fill=\"{elev}\" stroke=\"{bdr}\" stroke-width=\"2\"/>\
             <rect x=\"229\" y=\"85\" width=\"41\" height=\"41\" rx=\"4\" fill=\"{cor}\" fill-opacity=\"0.42\" stroke=\"{cor}\"/>\
             <rect x=\"276\" y=\"85\" width=\"41\" height=\"41\" rx=\"4\" fill=\"{acc}\" fill-opacity=\"0.38\" stroke=\"{acc}\"/>\
             <rect x=\"323\" y=\"85\" width=\"41\" height=\"41\" rx=\"4\" fill=\"{grn}\" fill-opacity=\"0.34\" stroke=\"{grn}\"/>\
             <rect x=\"370\" y=\"85\" width=\"41\" height=\"41\" rx=\"4\" fill=\"{blu}\" fill-opacity=\"0.30\" stroke=\"{blu}\"/>\
             <rect x=\"229\" y=\"132\" width=\"41\" height=\"41\" rx=\"4\" fill=\"{grn}\" fill-opacity=\"0.34\" stroke=\"{grn}\"/>\
             <rect x=\"276\" y=\"132\" width=\"41\" height=\"41\" rx=\"4\" fill=\"{blu}\" fill-opacity=\"0.30\" stroke=\"{blu}\"/>\
             <rect x=\"323\" y=\"132\" width=\"41\" height=\"41\" rx=\"4\" fill=\"{mut}\" fill-opacity=\"0.24\" stroke=\"{mut}\"/>\
             <rect x=\"229\" y=\"179\" width=\"41\" height=\"41\" rx=\"4\" fill=\"{blu}\" fill-opacity=\"0.30\" stroke=\"{blu}\"/>\
             <text x=\"249\" y=\"110\" text-anchor=\"middle\" fill=\"{pri}\" font-family=\"monospace\" font-size=\"13\" font-weight=\"700\">2048</text>\
             <text x=\"296\" y=\"110\" text-anchor=\"middle\" fill=\"{pri}\" font-family=\"monospace\" font-size=\"13\" font-weight=\"700\">512</text>",
            elev = t.bg_elev,
            bdr = t.border_subtle,
            cor = t.coral,
            acc = t.accent,
            grn = t.green,
            blu = t.blue,
            mut = t.text_muted,
            pri = t.text_primary
        ),
        "dracula_boss_3d" => format!(
            "<line x1=\"64\" y1=\"258\" x2=\"576\" y2=\"258\" stroke=\"{bdr}\" stroke-width=\"1.5\"/>\
             <line x1=\"90\" y1=\"78\" x2=\"320\" y2=\"168\" stroke=\"{bdr}\" stroke-width=\"1.2\"/>\
             <line x1=\"550\" y1=\"78\" x2=\"320\" y2=\"168\" stroke=\"{bdr}\" stroke-width=\"1.2\"/>\
             <polygon points=\"145,105 182,105 182,258 145,258\" fill=\"{bg}\" stroke=\"{blu}\" stroke-width=\"2\"/>\
             <polygon points=\"458,105 495,105 495,258 458,258\" fill=\"{bg}\" stroke=\"{blu}\" stroke-width=\"2\"/>\
             <polygon points=\"278,125 320,104 362,125 344,218 320,242 296,218\" fill=\"none\" stroke=\"{cor}\" stroke-width=\"2.2\"/>\
             <circle cx=\"320\" cy=\"168\" r=\"46\" fill=\"none\" stroke=\"{acc}\" stroke-dasharray=\"5 4\" stroke-width=\"1.6\"/>\
             <line x1=\"320\" y1=\"280\" x2=\"320\" y2=\"175\" stroke=\"{acc}\" stroke-width=\"2.6\"/>\
             <polygon points=\"224,188 234,174 244,188 234,202\" fill=\"none\" stroke=\"{grn}\" stroke-width=\"2\"/>\
             <polygon points=\"396,188 406,174 416,188 406,202\" fill=\"none\" stroke=\"{grn}\" stroke-width=\"2\"/>",
            bdr = t.border_subtle,
            bg = t.bg_ground,
            blu = t.blue,
            cor = t.coral,
            acc = t.accent,
            grn = t.green
        ),
        _ => format!(
            "<rect x=\"214\" y=\"82\" width=\"212\" height=\"194\" fill=\"none\" stroke=\"{acc}\" stroke-width=\"2\"/>\
             <rect x=\"240\" y=\"246\" width=\"26\" height=\"24\" fill=\"{blu}\"/>\
             <rect x=\"268\" y=\"246\" width=\"26\" height=\"24\" fill=\"{blu}\"/>\
             <rect x=\"296\" y=\"246\" width=\"26\" height=\"24\" fill=\"{grn}\"/>\
             <rect x=\"296\" y=\"220\" width=\"26\" height=\"24\" fill=\"{grn}\"/>\
             <rect x=\"352\" y=\"246\" width=\"26\" height=\"24\" fill=\"{cor}\"/>\
             <rect x=\"296\" y=\"122\" width=\"26\" height=\"24\" fill=\"{acc}\"/>\
             <rect x=\"268\" y=\"148\" width=\"26\" height=\"24\" fill=\"{acc}\"/>\
             <rect x=\"296\" y=\"148\" width=\"26\" height=\"24\" fill=\"{acc}\"/>\
             <rect x=\"324\" y=\"148\" width=\"26\" height=\"24\" fill=\"{acc}\"/>",
            acc = t.accent,
            blu = t.blue,
            grn = t.green,
            cor = t.coral
        ),
        }
    };
    b.push_str(&extra);
    b
}

/// Generate a deterministic SVG poster for a Classic 2D/3D Arcade game (`<= 4,000 B`).
pub fn game_poster(g: &GameEntry, t: &Tokens) -> String {
    let (body, badge, footer) = match g.slug.as_str() {
        "battlezone-3d" => (
            format!(
                "<polyline fill=\"none\" stroke=\"{}\" stroke-width=\"1.5\" points=\"40,175 110,120 175,155 245,98 315,150 390,108 465,160 535,118 600,175\"/>\
                 <line x1=\"40\" y1=\"175\" x2=\"600\" y2=\"175\" stroke=\"{}\" stroke-width=\"1.5\"/>\
                 <polygon points=\"240,235 280,195 360,195 400,235\" fill=\"{}\" stroke=\"{}\" stroke-width=\"2\"/>\
                 <rect x=\"292\" y=\"174\" width=\"56\" height=\"21\" fill=\"{}\" stroke=\"{}\" stroke-width=\"2\"/>\
                 <line x1=\"348\" y1=\"184\" x2=\"420\" y2=\"178\" stroke=\"{}\" stroke-width=\"2.5\"/>\
                 <circle cx=\"320\" cy=\"115\" r=\"20\" fill=\"none\" stroke=\"{}\" stroke-width=\"1.5\"/>",
                t.accent, t.border_subtle, t.bg_elev, t.green, t.bg_elev, t.accent, t.text_primary, t.coral
            ),
            format!("{} // {}", g.game_id, g.bundle.to_ascii_uppercase()),
            format!("era: {} | seed: {}", g.era_label(), g.seed),
        ),
        "tempest-3d" => (
            format!(
                "<polygon points=\"200,90 440,90 500,175 440,260 200,260 140,175\" fill=\"none\" stroke=\"{}\" stroke-width=\"2\"/>\
                 <polygon points=\"275,142 365,142 390,175 365,208 275,208 250,175\" fill=\"none\" stroke=\"{}\" stroke-width=\"1.5\"/>\
                 <line x1=\"200\" y1=\"90\" x2=\"275\" y2=\"142\" stroke=\"{}\" stroke-width=\"1.5\"/>\
                 <line x1=\"440\" y1=\"90\" x2=\"365\" y2=\"142\" stroke=\"{}\" stroke-width=\"1.5\"/>\
                 <line x1=\"500\" y1=\"175\" x2=\"390\" y2=\"175\" stroke=\"{}\" stroke-width=\"2\"/>\
                 <line x1=\"440\" y1=\"260\" x2=\"365\" y2=\"208\" stroke=\"{}\" stroke-width=\"1.5\"/>\
                 <line x1=\"200\" y1=\"260\" x2=\"275\" y2=\"208\" stroke=\"{}\" stroke-width=\"1.5\"/>\
                 <line x1=\"140\" y1=\"175\" x2=\"250\" y2=\"175\" stroke=\"{}\" stroke-width=\"1.5\"/>\
                 <circle cx=\"320\" cy=\"175\" r=\"10\" fill=\"{}\"/>",
                t.accent, t.blue, t.blue, t.blue, t.accent, t.blue, t.blue, t.blue, t.coral
            ),
            format!("{} // {}", g.game_id, g.bundle.to_ascii_uppercase()),
            format!("era: {} | seed: {}", g.era_label(), g.seed),
        ),
        "star-raiders-3d" => (
            format!(
                "<rect x=\"280\" y=\"135\" width=\"80\" height=\"80\" fill=\"none\" stroke=\"{}\" stroke-width=\"1.5\"/>\
                 <line x1=\"180\" y1=\"130\" x2=\"220\" y2=\"220\" stroke=\"{}\" stroke-width=\"2\"/>\
                 <line x1=\"460\" y1=\"130\" x2=\"420\" y2=\"220\" stroke=\"{}\" stroke-width=\"2\"/>\
                 <line x1=\"180\" y1=\"130\" x2=\"320\" y2=\"175\" stroke=\"{}\" stroke-width=\"1.5\"/>\
                 <line x1=\"460\" y1=\"130\" x2=\"320\" y2=\"175\" stroke=\"{}\" stroke-width=\"1.5\"/>\
                 <line x1=\"220\" y1=\"220\" x2=\"320\" y2=\"175\" stroke=\"{}\" stroke-width=\"1.5\"/>\
                 <line x1=\"420\" y1=\"220\" x2=\"320\" y2=\"175\" stroke=\"{}\" stroke-width=\"1.5\"/>\
                 <circle cx=\"320\" cy=\"175\" r=\"8\" fill=\"{}\"/>\
                 <circle cx=\"120\" cy=\"105\" r=\"3\" fill=\"{}\"/><circle cx=\"510\" cy=\"112\" r=\"3\" fill=\"{}\"/>",
                t.blue, t.coral, t.coral, t.text_primary, t.text_primary, t.green, t.green, t.accent, t.blue, t.blue
            ),
            format!("{} // {}", g.game_id, g.bundle.to_ascii_uppercase()),
            format!("era: {} | seed: {}", g.era_label(), g.seed),
        ),
        _ => (
            game_graphic(g, t),
            format!("{} // ARCADE WASM", g.game_id),
            format!("preset: {} | seed: {}", g.preset, g.seed),
        ),
    };
    wrap_poster(t, &badge, &g.title, &footer, &body)
}

fn finance_core_graphic(slug: &str, t: &Tokens) -> Option<String> {
    match slug {
        "income-inequality-gini" => Some(format!(
            "<rect x=\"72\" y=\"84\" width=\"496\" height=\"184\" rx=\"6\" fill=\"{}\" stroke=\"{}\"/>\
             <line x1=\"112\" y1=\"248\" x2=\"528\" y2=\"104\" stroke=\"{}\" stroke-width=\"1.5\" stroke-dasharray=\"5 4\"/>\
             <path d=\"M 112 248 Q 350 242 528 104\" fill=\"none\" stroke=\"{}\" stroke-width=\"3\"/>\
             <path d=\"M 112 248 Q 390 250 528 104\" fill=\"none\" stroke=\"{}\" stroke-width=\"2\"/>\
             <circle cx=\"440\" cy=\"178\" r=\"6\" fill=\"{}\"/>",
            t.bg_elev, t.border_subtle, t.text_muted, t.accent, t.coral, t.green
        )),
        "inflation-cpi-u" => Some(format!(
            "<rect x=\"72\" y=\"84\" width=\"496\" height=\"184\" rx=\"6\" fill=\"{}\" stroke=\"{}\"/>\
             <path d=\"M 104 236 L 196 226 L 288 206 L 380 162 L 472 132 L 536 106\" fill=\"none\" stroke=\"{}\" stroke-width=\"2.5\"/>\
             <path d=\"M 104 114 L 196 130 L 288 158 L 380 198 L 472 224 L 536 244\" fill=\"none\" stroke=\"{}\" stroke-width=\"2.5\"/>\
             <circle cx=\"380\" cy=\"162\" r=\"6\" fill=\"{}\"/><circle cx=\"380\" cy=\"198\" r=\"6\" fill=\"{}\"/>",
            t.bg_elev, t.border_subtle, t.coral, t.blue, t.accent, t.green
        )),
        "stock-market-history-shiller" => Some(format!(
            "<rect x=\"72\" y=\"84\" width=\"496\" height=\"184\" rx=\"6\" fill=\"{}\" stroke=\"{}\"/>\
             <path d=\"M 104 244 L 180 228 L 240 236 L 320 196 L 400 158 L 460 172 L 536 104\" fill=\"none\" stroke=\"{}\" stroke-width=\"2.5\"/>\
             <path d=\"M 104 244 L 180 232 L 240 240 L 320 208 L 400 176 L 460 188 L 536 128\" fill=\"none\" stroke=\"{}\" stroke-width=\"2\" stroke-dasharray=\"5 3\"/>\
             <circle cx=\"536\" cy=\"104\" r=\"6\" fill=\"{}\"/>",
            t.bg_elev, t.border_subtle, t.green, t.accent, t.green
        )),
        _ => None,
    }
}

fn finance_macro_graphic(slug: &str, t: &Tokens) -> Option<String> {
    match slug {
        "bond-duration-convexity" => Some(format!(
            "<rect x=\"72\" y=\"84\" width=\"496\" height=\"184\" rx=\"6\" fill=\"{}\" stroke=\"{}\"/>\
             <line x1=\"320\" y1=\"96\" x2=\"320\" y2=\"256\" stroke=\"{}\" stroke-width=\"1.2\" stroke-dasharray=\"4 3\"/>\
             <line x1=\"116\" y1=\"122\" x2=\"524\" y2=\"252\" stroke=\"{}\" stroke-width=\"2\" stroke-dasharray=\"5 3\"/>\
             <path d=\"M 116 102 Q 300 196 524 232\" fill=\"none\" stroke=\"{}\" stroke-width=\"2.8\"/>\
             <path d=\"M 116 108 Q 300 196 524 236\" fill=\"none\" stroke=\"{}\" stroke-width=\"2\"/>\
             <circle cx=\"320\" cy=\"187\" r=\"5\" fill=\"{}\"/><circle cx=\"440\" cy=\"218\" r=\"5\" fill=\"{}\"/>",
            t.bg_elev, t.border_subtle, t.text_muted, t.coral, t.accent, t.blue, t.green, t.accent
        )),
        "real-wage-productivity-gap" => Some(format!(
            "<rect x=\"72\" y=\"84\" width=\"496\" height=\"184\" rx=\"6\" fill=\"{}\" stroke=\"{}\"/>\
             <line x1=\"256\" y1=\"96\" x2=\"256\" y2=\"256\" stroke=\"{}\" stroke-width=\"1.2\" stroke-dasharray=\"4 3\"/>\
             <path d=\"M 104 244 L 256 196 L 390 146 L 536 98\" fill=\"none\" stroke=\"{}\" stroke-width=\"2.8\"/>\
             <path d=\"M 104 244 L 256 196 L 390 164 L 536 134\" fill=\"none\" stroke=\"{}\" stroke-width=\"2.2\"/>\
             <path d=\"M 104 244 L 256 196 L 390 184 L 536 168\" fill=\"none\" stroke=\"{}\" stroke-width=\"2\" stroke-dasharray=\"5 3\"/>\
             <circle cx=\"256\" cy=\"196\" r=\"5\" fill=\"{}\"/><circle cx=\"536\" cy=\"98\" r=\"5\" fill=\"{}\"/>",
            t.bg_elev, t.border_subtle, t.text_muted, t.accent, t.green, t.blue, t.coral, t.accent
        )),
        "phillips-curve-unemployment" => Some(format!(
            "<rect x=\"72\" y=\"84\" width=\"496\" height=\"184\" rx=\"6\" fill=\"{}\" stroke=\"{}\"/>\
             <line x1=\"288\" y1=\"96\" x2=\"288\" y2=\"256\" stroke=\"{}\" stroke-width=\"1.2\" stroke-dasharray=\"4 3\"/>\
             <line x1=\"112\" y1=\"112\" x2=\"520\" y2=\"242\" stroke=\"{}\" stroke-width=\"2.4\"/>\
             <line x1=\"112\" y1=\"164\" x2=\"520\" y2=\"206\" stroke=\"{}\" stroke-width=\"2\" stroke-dasharray=\"5 3\"/>\
             <line x1=\"112\" y1=\"124\" x2=\"520\" y2=\"228\" stroke=\"{}\" stroke-width=\"2.2\"/>\
             <circle cx=\"176\" cy=\"138\" r=\"5\" fill=\"{}\"/><circle cx=\"248\" cy=\"156\" r=\"5\" fill=\"{}\"/>\
             <circle cx=\"352\" cy=\"192\" r=\"5\" fill=\"{}\"/><circle cx=\"448\" cy=\"214\" r=\"5\" fill=\"{}\"/>",
            t.bg_elev,
            t.border_subtle,
            t.text_muted,
            t.blue,
            t.coral,
            t.accent,
            t.blue,
            t.green,
            t.coral,
            t.coral
        )),
        "federal-debt-to-gdp-dynamics" => Some(format!(
            "<rect x=\"72\" y=\"84\" width=\"496\" height=\"184\" rx=\"6\" fill=\"{}\" stroke=\"{}\"/>\
             <line x1=\"364\" y1=\"96\" x2=\"364\" y2=\"256\" stroke=\"{}\" stroke-width=\"1.2\" stroke-dasharray=\"4 3\"/>\
             <path d=\"M 104 226 L 176 232 L 248 202 L 304 206 L 364 152\" fill=\"none\" stroke=\"{}\" stroke-width=\"2.4\"/>\
             <path d=\"M 364 152 L 448 128 L 536 102\" fill=\"none\" stroke=\"{}\" stroke-width=\"2.6\"/>\
             <line x1=\"364\" y1=\"152\" x2=\"536\" y2=\"152\" stroke=\"{}\" stroke-width=\"2\" stroke-dasharray=\"5 3\"/>\
             <circle cx=\"364\" cy=\"152\" r=\"5\" fill=\"{}\"/><circle cx=\"536\" cy=\"102\" r=\"5\" fill=\"{}\"/>",
            t.bg_elev, t.border_subtle, t.text_muted, t.blue, t.coral, t.green, t.accent, t.coral
        )),
        _ => None,
    }
}

fn finance_rates_graphic(slug: &str, t: &Tokens) -> String {
    match slug {
        "yield-curve-treasury-spreads" => format!(
            "<rect x=\"72\" y=\"84\" width=\"496\" height=\"184\" rx=\"6\" fill=\"{}\" stroke=\"{}\"/>\
             <path d=\"M 104 128 Q 210 178 360 196 T 536 184\" fill=\"none\" stroke=\"{}\" stroke-width=\"2.8\"/>\
             <path d=\"M 104 128 Q 210 206 360 212 T 536 190\" fill=\"none\" stroke=\"{}\" stroke-width=\"2\" stroke-dasharray=\"5 3\"/>\
             <line x1=\"104\" y1=\"236\" x2=\"536\" y2=\"236\" stroke=\"{}\" stroke-width=\"1.2\"/>\
             <circle cx=\"176\" cy=\"166\" r=\"5\" fill=\"{}\"/><circle cx=\"324\" cy=\"194\" r=\"5\" fill=\"{}\"/>",
            t.bg_elev, t.border_subtle, t.coral, t.blue, t.text_muted, t.green, t.green
        ),
        "compound-interest-rule-of-72" => format!(
            "<rect x=\"72\" y=\"84\" width=\"496\" height=\"184\" rx=\"6\" fill=\"{}\" stroke=\"{}\"/>\
             <path d=\"M 104 246 Q 280 232 536 102\" fill=\"none\" stroke=\"{}\" stroke-width=\"2.8\"/>\
             <path d=\"M 104 246 Q 286 236 536 116\" fill=\"none\" stroke=\"{}\" stroke-width=\"2\"/>\
             <path d=\"M 104 246 Q 294 240 536 136\" fill=\"none\" stroke=\"{}\" stroke-width=\"1.8\" stroke-dasharray=\"5 3\"/>\
             <line x1=\"104\" y1=\"246\" x2=\"536\" y2=\"246\" stroke=\"{}\" stroke-width=\"1.2\"/>\
             <circle cx=\"356\" cy=\"178\" r=\"5\" fill=\"{}\"/><circle cx=\"536\" cy=\"102\" r=\"5\" fill=\"{}\"/>",
            t.bg_elev, t.border_subtle, t.accent, t.green, t.blue, t.text_muted, t.coral, t.accent
        ),
        "taylor-rule-fed-funds" => format!(
            "<rect x=\"72\" y=\"84\" width=\"496\" height=\"184\" rx=\"6\" fill=\"{}\" stroke=\"{}\"/>\
             <line x1=\"104\" y1=\"238\" x2=\"536\" y2=\"238\" stroke=\"{}\" stroke-width=\"1.2\"/>\
             <path d=\"M 104 214 L 180 184 L 240 104 L 310 176 L 390 236 L 460 236 L 536 176\" fill=\"none\" stroke=\"{}\" stroke-width=\"2.6\"/>\
             <path d=\"M 104 210 L 180 170 L 240 124 L 310 182 L 390 250 L 460 226 L 536 170\" fill=\"none\" stroke=\"{}\" stroke-width=\"2.1\" stroke-dasharray=\"5 3\"/>\
             <circle cx=\"240\" cy=\"104\" r=\"5\" fill=\"{}\"/><circle cx=\"390\" cy=\"236\" r=\"5\" fill=\"{}\"/>",
            t.bg_elev, t.border_subtle, t.text_muted, t.accent, t.blue, t.green, t.coral
        ),
        "housing-price-index-fhfa" => format!(
            "<rect x=\"72\" y=\"84\" width=\"496\" height=\"184\" rx=\"6\" fill=\"{}\" stroke=\"{}\"/>\
             <line x1=\"104\" y1=\"210\" x2=\"536\" y2=\"210\" stroke=\"{}\" stroke-width=\"1.2\" stroke-dasharray=\"4 3\"/>\
             <path d=\"M 104 246 L 176 232 L 260 212 L 348 164 L 408 182 L 478 134 L 536 102\" fill=\"none\" stroke=\"{}\" stroke-width=\"2.6\"/>\
             <path d=\"M 104 236 L 176 234 L 260 224 L 348 188 L 408 214 L 478 176 L 536 164\" fill=\"none\" stroke=\"{}\" stroke-width=\"2.2\"/>\
             <circle cx=\"348\" cy=\"164\" r=\"5\" fill=\"{}\"/><circle cx=\"536\" cy=\"102\" r=\"5\" fill=\"{}\"/>",
            t.bg_elev, t.border_subtle, t.coral, t.accent, t.blue, t.green, t.coral
        ),
        _ => format!(
            "<rect x=\"72\" y=\"84\" width=\"496\" height=\"184\" rx=\"6\" fill=\"{}\" stroke=\"{}\"/>\
             <line x1=\"104\" y1=\"124\" x2=\"536\" y2=\"232\" stroke=\"{}\" stroke-width=\"2\" stroke-dasharray=\"5 4\"/>\
             <circle cx=\"156\" cy=\"134\" r=\"5\" fill=\"{}\"/><circle cx=\"224\" cy=\"156\" r=\"5\" fill=\"{}\"/>\
             <circle cx=\"304\" cy=\"174\" r=\"5\" fill=\"{}\"/><circle cx=\"396\" cy=\"198\" r=\"5\" fill=\"{}\"/>\
             <circle cx=\"488\" cy=\"222\" r=\"6\" fill=\"{}\"/>",
            t.bg_elev, t.border_subtle, t.blue, t.green, t.green, t.accent, t.accent, t.coral
        ),
    }
}

fn finance_portfolio_graphic(slug: &str, t: &Tokens) -> Option<String> {
    match slug {
        "markowitz-efficient-frontier" => Some(format!(
            "<rect x=\"72\" y=\"84\" width=\"496\" height=\"184\" rx=\"6\" fill=\"{}\" stroke=\"{}\"/>\
             <line x1=\"104\" y1=\"236\" x2=\"536\" y2=\"104\" stroke=\"{}\" stroke-width=\"2.2\"/>\
             <path d=\"M 212 248 Q 148 196 212 162 Q 320 116 536 98\" fill=\"none\" stroke=\"{}\" stroke-width=\"2.8\"/>\
             <circle cx=\"176\" cy=\"192\" r=\"5\" fill=\"{}\"/>\
             <circle cx=\"316\" cy=\"171\" r=\"6\" fill=\"{}\"/>\
             <circle cx=\"428\" cy=\"130\" r=\"5\" fill=\"{}\"/>\
             <circle cx=\"236\" cy=\"214\" r=\"4\" fill=\"{}\"/>\
             <circle cx=\"348\" cy=\"198\" r=\"4\" fill=\"{}\"/>",
            t.bg_elev,
            t.border_subtle,
            t.green,
            t.accent,
            t.coral,
            t.green,
            t.accent,
            t.blue,
            t.blue
        )),
        "mortgage-amortization-refinance" => Some(format!(
            "<rect x=\"72\" y=\"84\" width=\"496\" height=\"184\" rx=\"6\" fill=\"{}\" stroke=\"{}\"/>\
             <line x1=\"176\" y1=\"96\" x2=\"176\" y2=\"256\" stroke=\"{}\" stroke-width=\"1.2\" stroke-dasharray=\"4 3\"/>\
             <line x1=\"248\" y1=\"96\" x2=\"248\" y2=\"256\" stroke=\"{}\" stroke-width=\"1.4\" stroke-dasharray=\"4 3\"/>\
             <path d=\"M 104 108 Q 340 124 536 250\" fill=\"none\" stroke=\"{}\" stroke-width=\"2.8\"/>\
             <path d=\"M 176 116 Q 360 154 536 250\" fill=\"none\" stroke=\"{}\" stroke-width=\"2.2\"/>\
             <rect x=\"124\" y=\"216\" width=\"16\" height=\"34\" fill=\"{}\"/>\
             <rect x=\"216\" y=\"204\" width=\"16\" height=\"46\" fill=\"{}\"/>\
             <rect x=\"320\" y=\"188\" width=\"16\" height=\"62\" fill=\"{}\"/>\
             <rect x=\"424\" y=\"172\" width=\"16\" height=\"78\" fill=\"{}\"/>\
             <circle cx=\"248\" cy=\"134\" r=\"5\" fill=\"{}\"/><circle cx=\"536\" cy=\"250\" r=\"5\" fill=\"{}\"/>",
            t.bg_elev,
            t.border_subtle,
            t.text_muted,
            t.blue,
            t.accent,
            t.green,
            t.coral,
            t.coral,
            t.green,
            t.green,
            t.blue,
            t.accent
        )),
        _ => None,
    }
}

/// Poster strokes `(colour, path)` for the simulations of `finance-pack-08` to `-12`.
fn finance_risk_strokes<'t>(slug: &str, t: &'t Tokens) -> Option<[(&'t str, &'static str); 4]> {
    let strokes = match slug {
        "sequence-of-returns-risk" => [
            (&t.text_muted, "M 104 248 H 536"),
            (&t.coral, "M 104 148 Q 200 206 300 214 T 536 248"),
            (&t.green, "M 104 148 Q 220 84 340 108 T 536 168"),
            (&t.accent, "M 104 148 H 128"),
        ],
        "kelly-criterion-log-growth" => [
            (&t.text_muted, "M 104 208 H 536"),
            (&t.accent, "M 104 208 Q 250 -12 380 208 Q 400 242 410 264"),
            (&t.green, "M 246 98 V 264"),
            (&t.blue, "M 380 196 V 220"),
        ],
        "corporate-credit-spreads-baa" => [
            (&t.text_muted, "M 104 248 H 536"),
            (&t.blue, "M 104 248 L 500 88"),
            (&t.coral, "M 104 248 Q 300 169 536 124"),
            (&t.green, "M 104 248 Q 320 206 536 182"),
        ],
        "dollar-cost-averaging-vs-lump-sum" => [
            (&t.text_muted, "M 104 248 H 536"),
            (&t.accent, "M 104 216 L 190 178 L 270 200 L 370 136 L 440 154 L 536 100"),
            (&t.blue, "M 104 216 L 190 208 L 270 206 L 370 160 L 440 170 L 536 124"),
            (&t.green, "M 120 248 V 238 M 150 248 V 238 M 180 248 V 238 M 210 248 V 238"),
        ],
        "equity-risk-premium-decomposition" => [
            (&t.text_muted, "M 104 248 H 536"),
            (&t.green, "M 120 248 V 214 H 180 V 180 H 240 V 144 H 300 V 108 H 360"),
            (&t.blue, "M 380 108 V 176 H 440"),
            (&t.accent, "M 360 108 H 380 M 460 248 V 176 H 520 V 248"),
        ],
        "portfolio-rebalancing-bonus" => [
            (&t.text_muted, "M 104 248 H 536"),
            (&t.coral, "M 104 190 L 180 172 L 250 180 L 340 142 L 430 130 L 536 102"),
            (&t.green, "M 104 190 L 180 172 V 190 L 250 200 V 190 L 340 160 V 190 L 430 180 V 190 L 536 166"),
            (&t.accent, "M 104 190 H 128"),
        ],
        "tax-advantaged-compound-drag" => [
            (&t.text_muted, "M 104 252 H 536"),
            (&t.coral, "M 104 240 Q 370 222 536 158"),
            (&t.green, "M 104 240 Q 380 204 536 104"),
            (&t.accent, "M 522 104 H 550"),
        ],
        "bank-run-diamond-dybvig" => [
            (&t.text_muted, "M 104 252 H 536"),
            (&t.green, "M 104 108 Q 260 112 330 160 T 420 252"),
            (&t.coral, "M 104 160 H 372 Q 440 186 536 200"),
            (&t.blue, "M 330 148 V 172"),
        ],
        "hyperinflation-cagan-money-demand" => [
            (&t.text_muted, "M 104 252 H 536"),
            (&t.coral, "M 104 172 H 536"),
            (
                &t.accent,
                "M 104 252 C 150 56 214 60 284 148 S 430 240 536 246",
            ),
            (&t.green, "M 202 88 V 112"),
        ],
        "federal-budget-deficits" => [
            (&t.text_muted, "M 104 188 H 536"),
            (&t.green, "M 128 188 V 108 H 208 V 188"),
            (&t.blue, "M 248 188 V 124 H 328 V 188"),
            (&t.coral, "M 368 188 V 244 H 448 V 188"),
        ],
        "okuns-law-output-gap" => [
            (&t.text_muted, "M 104 176 H 536 M 320 100 V 252"),
            (&t.blue, "M 136 108 L 504 244"),
            (
                &t.accent,
                "M 176 138 h 8 M 244 130 h 8 M 300 182 h 8 M 372 178 h 8 M 440 236 h 8",
            ),
            (&t.green, "M 216 138 h 12"),
        ],
        "social-security-trust-fund" => [
            (&t.text_muted, "M 104 248 H 536"),
            (&t.accent, "M 104 168 Q 200 120 280 150 T 420 248 H 536"),
            (&t.coral, "M 104 208 L 400 118 H 536"),
            (&t.green, "M 104 188 H 536"),
        ],
        "purchasing-power-parity-fx" => [
            (&t.text_muted, "M 104 224 H 536"),
            (&t.green, "M 104 224 Q 320 206 536 176"),
            (&t.blue, "M 104 108 Q 200 190 536 196"),
            (
                &t.accent,
                "M 104 108 L 150 152 L 190 148 L 240 186 L 300 178 L 360 204 L 430 182 L 536 190",
            ),
        ],
        "tips-breakeven-inflation" => [
            (&t.text_muted, "M 104 180 H 536"),
            (&t.green, "M 104 248 L 536 104"),
            (&t.blue, "M 308 104 V 248"),
            (&t.coral, "M 326 104 V 248"),
        ],
        "gini-tax-transfer-redistribution" => [
            (&t.text_muted, "M 200 248 H 440 V 104"),
            (&t.text_muted, "M 200 248 L 440 104"),
            (
                &t.coral,
                "M 200 248 L 248 244 L 296 232 L 344 212 L 392 180 L 440 104",
            ),
            (
                &t.green,
                "M 200 248 L 248 238 L 296 222 L 344 198 L 392 162 L 440 104",
            ),
        ],
        _ => return None,
    };
    Some(strokes.map(|(ink, path)| (ink.as_str(), path)))
}

fn finance_risk_graphic(slug: &str, t: &Tokens) -> Option<String> {
    let strokes: String = finance_risk_strokes(slug, t)?
        .iter()
        .map(|(ink, path)| {
            format!("<path d=\"{path}\" fill=\"none\" stroke=\"{ink}\" stroke-width=\"2.8\"/>")
        })
        .collect();
    Some(format!(
        "<rect x=\"72\" y=\"84\" width=\"496\" height=\"184\" rx=\"6\" fill=\"{}\" stroke=\"{}\"/>{strokes}",
        t.bg_elev, t.border_subtle
    ))
}

/// Generate a deterministic SVG poster for a cited financial simulation (`<= 4,000 B`).
pub fn finance_poster(f: &FinanceEntry, t: &Tokens) -> String {
    let body = finance_core_graphic(&f.slug, t)
        .or_else(|| finance_macro_graphic(&f.slug, t))
        .or_else(|| finance_portfolio_graphic(&f.slug, t))
        .or_else(|| finance_risk_graphic(&f.slug, t))
        .unwrap_or_else(|| finance_rates_graphic(&f.slug, t));
    let badge = format!("{} // CITED FINANCE ({})", f.finance_id, f.license_spdx);
    let footer = format!("vintage: {} | pack: {}", f.vintage_date, f.bundle);
    wrap_poster(t, &badge, &f.title, &footer, &body)
}

/// Generate a deterministic SVG poster for Declarative Game Studio (`posters/games/studio.svg`, `<= 4,000 B`).
pub fn studio_poster(g: &crate::content::GameStudioEntry, t: &Tokens) -> String {
    let body = format!(
        "<rect x=\"72\" y=\"84\" width=\"210\" height=\"186\" rx=\"6\" fill=\"{}\" stroke=\"{}\"/>\
         <rect x=\"88\" y=\"102\" width=\"178\" height=\"18\" rx=\"3\" fill=\"{}\" stroke=\"{}\"/>\
         <rect x=\"88\" y=\"132\" width=\"130\" height=\"12\" rx=\"2\" fill=\"{}\"/>\
         <rect x=\"88\" y=\"154\" width=\"160\" height=\"12\" rx=\"2\" fill=\"{}\"/>\
         <rect x=\"88\" y=\"176\" width=\"144\" height=\"12\" rx=\"2\" fill=\"{}\"/>\
         <rect x=\"88\" y=\"204\" width=\"96\" height=\"22\" rx=\"4\" fill=\"{}\"/>\
         <rect x=\"308\" y=\"84\" width=\"260\" height=\"186\" rx=\"6\" fill=\"{}\" stroke=\"{}\"/>\
         <polygon points=\"376,220 438,142 500,220\" fill=\"none\" stroke=\"{}\" stroke-width=\"2.5\"/>\
         <line x1=\"332\" y1=\"238\" x2=\"544\" y2=\"238\" stroke=\"{}\" stroke-width=\"1.5\"/>\
         <circle cx=\"438\" cy=\"142\" r=\"9\" fill=\"{}\"/>\
         <circle cx=\"376\" cy=\"220\" r=\"7\" fill=\"{}\"/>\
         <circle cx=\"500\" cy=\"220\" r=\"7\" fill=\"{}\"/>",
        t.bg_elev,
        t.border_subtle,
        t.bg_surface,
        t.accent,
        t.text_secondary,
        t.green,
        t.blue,
        t.accent,
        t.bg_ground,
        t.accent,
        t.green,
        t.border_subtle,
        t.coral,
        t.green,
        t.accent,
    );
    let badge = format!("{} // 2D+3D WEBGL2 + APR1", g.studio_id);
    let footer = format!("contract: {} | seed: {}", g.contract, g.seed);
    wrap_poster(t, &badge, &g.title, &footer, &body)
}

/// Generate a deterministic SVG poster for an OSS CLI terminal loop (`<= 4,000 B`).
pub fn terminal_poster(term: &TerminalEntry, t: &Tokens) -> String {
    let short_sha: String = term.sha256.chars().take(16).collect();
    let cmd_preview: String = term.command.chars().take(48).collect();
    let cmd_esc = escape_text(&cmd_preview);
    let body = format!(
        "<rect x=\"48\" y=\"74\" width=\"544\" height=\"204\" rx=\"6\" fill=\"{ground}\" stroke=\"{bdr}\" stroke-width=\"1.5\"/>\
         <line x1=\"48\" y1=\"104\" x2=\"592\" y2=\"104\" stroke=\"{bdr}\"/>\
         <circle cx=\"70\" cy=\"89\" r=\"5\" fill=\"{cor}\"/>\
         <circle cx=\"88\" cy=\"89\" r=\"5\" fill=\"{acc}\"/>\
         <circle cx=\"106\" cy=\"89\" r=\"5\" fill=\"{grn}\"/>\
         <text x=\"68\" y=\"134\" fill=\"{acc}\" font-family=\"monospace\" font-size=\"13\" font-weight=\"700\">$ {cmd_esc}</text>\
         <rect x=\"68\" y=\"152\" width=\"340\" height=\"10\" rx=\"2\" fill=\"{sec}\"/>\
         <rect x=\"68\" y=\"174\" width=\"420\" height=\"10\" rx=\"2\" fill=\"{blu}\"/>\
         <rect x=\"68\" y=\"196\" width=\"280\" height=\"10\" rx=\"2\" fill=\"{mut}\"/>\
         <rect x=\"68\" y=\"224\" width=\"220\" height=\"12\" rx=\"2\" fill=\"{grn}\"/>",
        ground = t.bg_ground,
        bdr = t.border_subtle,
        cor = t.coral,
        acc = t.accent,
        grn = t.green,
        sec = t.text_secondary,
        blu = t.blue,
        mut = t.text_muted,
    );
    let badge = format!("TERM // {}", term.tool.to_ascii_uppercase());
    let footer = format!("exit {} | sha256:{short_sha}", term.exit_code);
    wrap_poster(t, &badge, &term.title, &footer, &body)
}

/// Generate a deterministic SVG poster for the U.S. Economic Atlas (`posters/maps/us-economic-atlas.svg`, `<= 4,000 B`).
pub fn maps_atlas_poster(m: &crate::content::MapsDatasetLock, t: &Tokens) -> String {
    let body = format!(
        "<rect x=\"72\" y=\"84\" width=\"496\" height=\"186\" rx=\"6\" fill=\"{}\" stroke=\"{}\"/>\
         <polygon points=\"146,126 164,116 182,126 182,146 164,156 146,146\" fill=\"{}\" stroke=\"{}\"/>\
         <polygon points=\"186,126 204,116 222,126 222,146 204,156 186,146\" fill=\"{}\" stroke=\"{}\"/>\
         <polygon points=\"226,126 244,116 262,126 262,146 244,156 226,146\" fill=\"{}\" stroke=\"{}\"/>\
         <polygon points=\"266,126 284,116 302,126 302,146 284,156 266,146\" fill=\"{}\" stroke=\"{}\"/>\
         <polygon points=\"306,126 324,116 342,126 342,146 324,156 306,146\" fill=\"{}\" stroke=\"{}\"/>\
         <polygon points=\"346,126 364,116 382,126 382,146 364,156 346,146\" fill=\"{}\" stroke=\"{}\"/>\
         <polygon points=\"386,126 404,116 422,126 422,146 404,156 386,146\" fill=\"{}\" stroke=\"{}\"/>\
         <polygon points=\"166,158 184,148 202,158 202,178 184,188 166,178\" fill=\"{}\" stroke=\"{}\"/>\
         <polygon points=\"206,158 224,148 242,158 242,178 224,188 206,178\" fill=\"{}\" stroke=\"{}\"/>\
         <polygon points=\"246,158 264,148 282,158 282,178 264,188 246,178\" fill=\"{}\" stroke=\"{}\"/>\
         <polygon points=\"286,158 304,148 322,158 322,178 304,188 286,178\" fill=\"{}\" stroke=\"{}\"/>\
         <polygon points=\"326,158 344,148 362,158 362,178 344,188 326,178\" fill=\"{}\" stroke=\"{}\"/>\
         <polygon points=\"366,158 384,148 402,158 402,178 384,188 366,178\" fill=\"{}\" stroke=\"{}\"/>\
         <polygon points=\"406,158 424,148 442,158 442,178 424,188 406,178\" fill=\"{}\" stroke=\"{}\"/>\
         <rect x=\"88\" y=\"204\" width=\"82\" height=\"48\" rx=\"4\" fill=\"{}\" stroke=\"{}\" stroke-dasharray=\"4 3\"/>\
         <text x=\"96\" y=\"224\" fill=\"{}\" font-family=\"monospace\" font-size=\"10\">AK 0.35x</text>\
         <rect x=\"458\" y=\"104\" width=\"94\" height=\"148\" rx=\"4\" fill=\"{}\" stroke=\"{}\"/>\
         <rect x=\"470\" y=\"122\" width=\"70\" height=\"10\" rx=\"2\" fill=\"{}\"/>\
         <rect x=\"470\" y=\"144\" width=\"58\" height=\"10\" rx=\"2\" fill=\"{}\"/>\
         <rect x=\"470\" y=\"166\" width=\"64\" height=\"10\" rx=\"2\" fill=\"{}\"/>\
         <rect x=\"470\" y=\"188\" width=\"46\" height=\"10\" rx=\"2\" fill=\"{}\"/>",
        t.bg_ground,
        t.border_subtle,
        t.blue,
        t.bg_ground,
        t.green,
        t.bg_ground,
        t.accent,
        t.bg_ground,
        t.green,
        t.bg_ground,
        t.blue,
        t.bg_ground,
        t.accent,
        t.bg_ground,
        t.coral,
        t.bg_ground,
        t.green,
        t.bg_ground,
        t.accent,
        t.bg_ground,
        t.coral,
        t.bg_ground,
        t.blue,
        t.bg_ground,
        t.green,
        t.bg_ground,
        t.accent,
        t.bg_ground,
        t.blue,
        t.bg_ground,
        t.bg_elev,
        t.border_subtle,
        t.text_muted,
        t.bg_elev,
        t.border_subtle,
        t.accent,
        t.green,
        t.blue,
        t.coral,
    );
    let badge = format!("APR-MAP-001 // {} // US-Gov-PD", m.projection);
    let footer = format!(
        "{} jurisdictions | {}-{} | {} lenses",
        m.jurisdiction_count,
        m.year_range[0],
        m.year_range[1],
        m.lens.len()
    );
    wrap_poster(t, &badge, "U.S. Economic Atlas", &footer, &body)
}

/// Generate a deterministic SVG poster for a `/notebooks/<slug>/` page (`<= 4,000 B`, tokens-only).
pub fn notebook_poster(n: &crate::content::NotebookEntry, t: &Tokens) -> String {
    let body = match n.slug.as_str() {
        "anscombe-simpson-paradox" => format!(
            "<rect x=\"72\" y=\"84\" width=\"236\" height=\"86\" rx=\"4\" fill=\"{}\" stroke=\"{}\"/>\
             <rect x=\"328\" y=\"84\" width=\"236\" height=\"86\" rx=\"4\" fill=\"{}\" stroke=\"{}\"/>\
             <rect x=\"72\" y=\"182\" width=\"236\" height=\"86\" rx=\"4\" fill=\"{}\" stroke=\"{}\"/>\
             <rect x=\"328\" y=\"182\" width=\"236\" height=\"86\" rx=\"4\" fill=\"{}\" stroke=\"{}\"/>\
             <line x1=\"90\" y1=\"156\" x2=\"290\" y2=\"102\" stroke=\"{}\" stroke-width=\"2\" stroke-dasharray=\"4 3\"/>\
             <line x1=\"346\" y1=\"156\" x2=\"546\" y2=\"102\" stroke=\"{}\" stroke-width=\"2\" stroke-dasharray=\"4 3\"/>\
             <line x1=\"90\" y1=\"254\" x2=\"290\" y2=\"200\" stroke=\"{}\" stroke-width=\"2\" stroke-dasharray=\"4 3\"/>\
             <line x1=\"346\" y1=\"254\" x2=\"546\" y2=\"200\" stroke=\"{}\" stroke-width=\"2\" stroke-dasharray=\"4 3\"/>\
             <circle cx=\"140\" cy=\"142\" r=\"4\" fill=\"{}\"/><circle cx=\"210\" cy=\"124\" r=\"4\" fill=\"{}\"/>\
             <circle cx=\"420\" cy=\"112\" r=\"4\" fill=\"{}\"/><circle cx=\"210\" cy=\"194\" r=\"5\" fill=\"{}\"/>\
             <circle cx=\"526\" cy=\"202\" r=\"5\" fill=\"{}\"/>",
            t.bg_elev, t.border_subtle, t.bg_elev, t.border_subtle, t.bg_elev, t.border_subtle,
            t.bg_elev, t.border_subtle, t.accent, t.accent, t.accent, t.accent,
            t.blue, t.blue, t.green, t.coral, t.accent
        ),
        _ => format!(
            "<rect x=\"72\" y=\"84\" width=\"496\" height=\"58\" rx=\"4\" fill=\"{}\" stroke=\"{}\"/>\
             <rect x=\"72\" y=\"148\" width=\"496\" height=\"56\" rx=\"4\" fill=\"{}\" stroke=\"{}\"/>\
             <rect x=\"72\" y=\"210\" width=\"496\" height=\"56\" rx=\"4\" fill=\"{}\" stroke=\"{}\"/>\
             <path d=\"M 92 132 L 190 124 L 290 112 L 410 100 L 548 92\" fill=\"none\" stroke=\"{}\" stroke-width=\"2.5\"/>\
             <path d=\"M 92 176 L 160 162 L 228 190 L 296 164 L 364 188 L 432 162 L 500 186 L 548 172\" fill=\"none\" stroke=\"{}\" stroke-width=\"2\"/>\
             <path d=\"M 92 238 L 190 232 L 290 246 L 410 234 L 548 242\" fill=\"none\" stroke=\"{}\" stroke-width=\"2\"/>",
            t.bg_elev, t.border_subtle, t.bg_elev, t.border_subtle, t.bg_elev, t.border_subtle,
            t.accent, t.green, t.coral
        ),
    };
    let badge = format!("{} // SOVEREIGN NOTEBOOK ({})", n.notebook_id, n.domain);
    let footer = format!("seed: {} | {} | pack: {}", n.seed, n.license_spdx, n.bundle);
    wrap_poster(t, &badge, &n.title, &footer, &body)
}

/// Generate `favicon.svg` using strictly design-token colors.
pub fn favicon(t: &Tokens) -> String {
    format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 64 64\" width=\"64\" height=\"64\">\
         <rect width=\"64\" height=\"64\" rx=\"12\" fill=\"{}\"/>\
         <rect x=\"4\" y=\"4\" width=\"56\" height=\"56\" rx=\"9\" fill=\"{}\" stroke=\"{}\" stroke-width=\"2\"/>\
         <text x=\"32\" y=\"42\" text-anchor=\"middle\" fill=\"{}\" font-family=\"monospace\" font-size=\"26\" font-weight=\"700\">P</text>\
         </svg>\n",
        t.bg_ground, t.bg_surface, t.accent, t.accent
    )
}

/// Generate the deterministic site-wide OpenGraph SVG card rasterized to `posters/site-og.png`.
pub fn site_og_svg(c: &Content) -> String {
    let t = &c.tokens;
    let total = c.product_count();
    let body = format!(
        "<rect x=\"48\" y=\"76\" width=\"544\" height=\"196\" rx=\"6\" fill=\"{elev}\" stroke=\"{bdr}\" stroke-width=\"1.5\"/>\
         <rect x=\"72\" y=\"100\" width=\"112\" height=\"58\" rx=\"4\" fill=\"{ground}\" stroke=\"{acc}\" stroke-width=\"1.5\"/>\
         <text x=\"128\" y=\"128\" text-anchor=\"middle\" fill=\"{acc}\" font-family=\"monospace\" font-size=\"18\" font-weight=\"700\">{models}</text>\
         <text x=\"128\" y=\"146\" text-anchor=\"middle\" fill=\"{mut}\" font-family=\"monospace\" font-size=\"10\">.APR MODELS</text>\
         <rect x=\"200\" y=\"100\" width=\"112\" height=\"58\" rx=\"4\" fill=\"{ground}\" stroke=\"{grn}\" stroke-width=\"1.5\"/>\
         <text x=\"256\" y=\"128\" text-anchor=\"middle\" fill=\"{grn}\" font-family=\"monospace\" font-size=\"18\" font-weight=\"700\">{sims}</text>\
         <text x=\"256\" y=\"146\" text-anchor=\"middle\" fill=\"{mut}\" font-family=\"monospace\" font-size=\"10\">SIMULATIONS</text>\
         <rect x=\"328\" y=\"100\" width=\"112\" height=\"58\" rx=\"4\" fill=\"{ground}\" stroke=\"{blu}\" stroke-width=\"1.5\"/>\
         <text x=\"384\" y=\"128\" text-anchor=\"middle\" fill=\"{blu}\" font-family=\"monospace\" font-size=\"18\" font-weight=\"700\">{games}</text>\
         <text x=\"384\" y=\"146\" text-anchor=\"middle\" fill=\"{mut}\" font-family=\"monospace\" font-size=\"10\">WASM GAMES</text>\
         <rect x=\"456\" y=\"100\" width=\"112\" height=\"58\" rx=\"4\" fill=\"{ground}\" stroke=\"{cor}\" stroke-width=\"1.5\"/>\
         <text x=\"512\" y=\"128\" text-anchor=\"middle\" fill=\"{cor}\" font-family=\"monospace\" font-size=\"18\" font-weight=\"700\">{total}</text>\
         <text x=\"512\" y=\"146\" text-anchor=\"middle\" fill=\"{mut}\" font-family=\"monospace\" font-size=\"10\">ARTIFACTS</text>\
         <line x1=\"72\" y1=\"182\" x2=\"568\" y2=\"182\" stroke=\"{bdr}\" stroke-width=\"1\"/>\
         <text x=\"72\" y=\"210\" fill=\"{pri}\" font-family=\"monospace\" font-size=\"14\" font-weight=\"700\">Pure-Rust + WebAssembly // Zero Hand-Written JS</text>\
         <text x=\"72\" y=\"236\" fill=\"{sec}\" font-family=\"monospace\" font-size=\"9\">Models | Sims | Solutions | Sheets | Math | Games | Maps | Finance | Notebooks | CLI</text>",
        elev = t.bg_elev,
        bdr = t.border_subtle,
        ground = t.bg_ground,
        acc = t.accent,
        grn = t.green,
        blu = t.blue,
        cor = t.coral,
        mut = t.text_muted,
        pri = t.text_primary,
        sec = t.text_secondary,
        models = c.models.len(),
        sims = c.simulations.len(),
        games = c.games.len(),
    );
    let footer = format!("{total} reproducible Sovereign AI Stack artifacts | paiml.com");
    wrap_poster(t, &c.site.hero_eyebrow, &c.site.title, &footer, &body)
}

fn og_fontdb() -> &'static Arc<resvg::usvg::fontdb::Database> {
    static DB: OnceLock<Arc<resvg::usvg::fontdb::Database>> = OnceLock::new();
    DB.get_or_init(|| {
        let mut db = resvg::usvg::fontdb::Database::new();
        db.load_font_data(FONT_MONO_REGULAR.to_vec());
        db.load_font_data(FONT_MONO_BOLD.to_vec());
        db.set_monospace_family("Liberation Mono");
        db.set_sans_serif_family("Liberation Mono");
        db.set_serif_family("Liberation Mono");
        Arc::new(db)
    })
}

fn parse_hex_rgb(hex: &str) -> Result<(u8, u8, u8), String> {
    let raw = hex.strip_prefix('#').unwrap_or(hex);
    if raw.len() != 6 {
        return Err(format!("invalid hex color '{hex}'"));
    }
    let parse_ch = |slice: &str| {
        u8::from_str_radix(slice, 16).map_err(|e| format!("invalid hex '{hex}': {e}"))
    };
    Ok((
        parse_ch(&raw[0..2])?,
        parse_ch(&raw[2..4])?,
        parse_ch(&raw[4..6])?,
    ))
}

fn enforce_og_png_budget(bytes: Vec<u8>, max_bytes: usize) -> Result<Vec<u8>, String> {
    if bytes.len() > max_bytes {
        return Err(format!(
            "OG PNG {} B exceeds {max_bytes} B budget",
            bytes.len()
        ));
    }
    Ok(bytes)
}

/// Rasterize an SVG poster into a deterministic 1200x630 PNG (`<= 307,200 B`).
pub fn rasterize_svg_to_og_png(svg: &str, bg_hex: &str) -> Result<Vec<u8>, String> {
    let (r, g, b) = parse_hex_rgb(bg_hex)?;
    let opts = resvg::usvg::Options {
        font_family: "Liberation Mono".to_string(),
        fontdb: Arc::clone(og_fontdb()),
        ..resvg::usvg::Options::default()
    };
    let tree = resvg::usvg::Tree::from_str(svg, &opts)
        .map_err(|e| format!("SVG parse failed for OG PNG rasterization: {e}"))?;
    let mut pixmap = resvg::tiny_skia::Pixmap::new(OG_PNG_WIDTH, OG_PNG_HEIGHT)
        .expect("1200x630 pixmap dimensions are valid");
    pixmap.fill(resvg::tiny_skia::Color::from_rgba8(r, g, b, 255));
    let sz = tree.size();
    let scale = (OG_PNG_WIDTH as f32 / sz.width()).min(OG_PNG_HEIGHT as f32 / sz.height());
    let tx = (OG_PNG_WIDTH as f32 - sz.width() * scale) * 0.5;
    let ty = (OG_PNG_HEIGHT as f32 - sz.height() * scale) * 0.5;
    let xform = resvg::tiny_skia::Transform::from_scale(scale, scale).post_translate(tx, ty);
    resvg::render(&tree, xform, &mut pixmap.as_mut());
    let bytes = pixmap.encode_png().expect("valid pixmap encodes to PNG");
    enforce_og_png_budget(bytes, MAX_OG_PNG_BYTES)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::content::load;
    use std::path::Path;

    fn assert_posters<T>(items: &[T], slug: impl Fn(&T) -> &str, render: impl Fn(&T) -> String) {
        for item in items {
            let name = slug(item);
            assert!(!name.is_empty());
            let svg = render(item);
            assert!(svg.len() <= 4_000, "{name} poster too large");
            assert_eq!(svg, render(item));
        }
    }

    #[test]
    fn generates_bounded_deterministic_posters_for_entire_catalog() {
        let content_dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../content");
        let c = load(&content_dir).expect("content loads");
        let t = &c.tokens;
        assert_posters(&c.models, |m| &m.slug, |m| model_poster(m, t));
        assert_posters(&c.simulations, |s| &s.slug, |s| sim_poster(s, t));
        assert_posters(
            &c.solutions,
            |s| &s.slug,
            |s| solution_poster(s, &crate::feed::solution_receipt_sha256(s), t),
        );
        assert_posters(
            &c.cheatsheets,
            |s| &s.slug,
            |s| cheatsheet_poster(s, &crate::feed::cheatsheet_receipt_sha256(s), t),
        );
        assert_posters(&c.math, |m| &m.slug, |m| math_poster(m, t));
        assert_posters(&c.games, |g| &g.slug, |g| game_poster(g, t));
        assert_posters(&c.finance, |f| &f.slug, |f| finance_poster(f, t));
        assert_posters(&c.notebooks, |n| &n.slug, |n| notebook_poster(n, t));
        assert_posters(&c.terminals, |x| &x.slug, |x| terminal_poster(x, t));
        let fav = favicon(t);
        assert!(fav.contains(&t.accent));
        let st = studio_poster(&c.game_studio, t);
        assert!(st.len() <= 4_000, "studio poster too large: {}", st.len());
        assert_eq!(st, studio_poster(&c.game_studio, t));
        let mp = maps_atlas_poster(&c.maps_atlas, t);
        assert!(mp.len() <= 4_000, "maps poster too large: {}", mp.len());
        assert_eq!(mp, maps_atlas_poster(&c.maps_atlas, t));

        let site_svg = site_og_svg(&c);
        assert!(site_svg.contains(&c.product_count().to_string()));
        let png_a = rasterize_svg_to_og_png(&site_svg, &t.bg_ground).expect("site PNG rasterizes");
        let png_b = rasterize_svg_to_og_png(&site_svg, &t.bg_ground).expect("deterministic");
        assert_eq!(png_a, png_b);
        assert!(png_a.starts_with(&[0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a]));
        assert_eq!(&png_a[12..16], b"IHDR");
        assert_eq!(
            u32::from_be_bytes(png_a[16..20].try_into().unwrap()),
            OG_PNG_WIDTH
        );
        assert_eq!(
            u32::from_be_bytes(png_a[20..24].try_into().unwrap()),
            OG_PNG_HEIGHT
        );
        assert!(png_a.len() <= MAX_OG_PNG_BYTES);

        assert!(parse_hex_rgb("#fff").is_err());
        assert!(parse_hex_rgb("#zzzzzz").is_err());
        assert!(rasterize_svg_to_og_png("<not-valid-svg", &t.bg_ground).is_err());
        assert!(enforce_og_png_budget(vec![0; 16], 8).is_err());
    }
}
