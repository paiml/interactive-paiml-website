//! Stylesheet emitter for interactive.paiml.com (Obsidian + Amber-Gold Sovereign AI Stack).
//! Every color in `site.css` is sourced directly from `Tokens`.

use crate::content::Tokens;

/// Render the complete `site.css` from `Tokens`.
pub fn render_css(t: &Tokens) -> String {
    format!(
        ":root {{\n\
         color-scheme: dark;\n\
         --bg-ground: {bg_ground};\n\
         --bg-surface: {bg_surface};\n\
         --bg-elev: {bg_elev};\n\
         --border-subtle: {border_subtle};\n\
         --text-primary: {text_primary};\n\
         --text-secondary: {text_secondary};\n\
         --text-muted: {text_muted};\n\
         --accent: {accent};\n\
         --accent-ink: {accent_ink};\n\
         --green: {green};\n\
         --blue: {blue};\n\
         --coral: {coral};\n\
         --font-mono: \"JetBrains Mono\", ui-monospace, SFMono-Regular, Menlo, Consolas, monospace;\n\
         }}\n\
         *, *::before, *::after {{ box-sizing: border-box; }}\n\
         html {{ background: var(--bg-ground); color: var(--text-primary); font-family: var(--font-mono); line-height: 1.6; overflow-x: clip; }}\n\
         body {{ margin: 0; background: var(--bg-ground); color: var(--text-primary); min-height: 100vh; overflow-x: clip; }}\n\
         img, svg, canvas {{ max-width: 100%; height: auto; display: block; }}\n\
         a {{ color: var(--accent); text-decoration-thickness: 1.5px; text-underline-offset: 3px; }}\n\
         a:hover, a:focus-visible {{ color: var(--text-primary); outline: 2px solid var(--accent); outline-offset: 2px; }}\n\
         .skip-link {{ position: absolute; left: -9999px; top: 0; padding: 12px 16px; background: var(--accent); color: var(--accent-ink); font-weight: 700; opacity: 0; pointer-events: none; }}\n\
         .skip-link:focus {{ left: 16px; top: 16px; z-index: 100; opacity: 1; pointer-events: auto; }}\n\
         input[type=\"range\"] {{ width: 100%; max-width: 100%; min-width: 0; margin: 0; box-sizing: border-box; accent-color: var(--accent); }}\n\
         .wrap {{ max-width: 1200px; margin: 0 auto; padding: 0 20px; }}\n\
         .site-header {{ border-bottom: 1px solid var(--border-subtle); background: var(--bg-surface); }}\n\
         .nav-bar {{ display: flex; flex-wrap: wrap; align-items: center; justify-content: space-between; gap: 12px; padding: 14px 0; }}\n\
         .brand-link {{ font-weight: 700; font-size: 1rem; color: var(--text-primary); text-decoration: none; min-height: 44px; display: inline-flex; align-items: center; gap: 8px; }}\n\
         .brand-dot {{ color: var(--accent); }}\n\
         .nav-links {{ display: flex; flex-wrap: wrap; gap: 8px; }}\n\
         .nav-links a {{ min-height: 44px; min-width: 44px; padding: 8px 14px; display: inline-flex; align-items: center; border: 1px solid var(--border-subtle); border-radius: 6px; text-decoration: none; color: var(--text-secondary); font-size: 0.9rem; }}\n\
         .nav-links a:hover {{ border-color: var(--accent); color: var(--accent); }}\n\
         main {{ padding: 32px 0 48px; }}\n\
         section {{ margin-bottom: 48px; }}\n\
         .eyebrow {{ color: var(--accent); font-size: 0.8rem; font-weight: 700; letter-spacing: 0.08em; text-transform: uppercase; margin: 0 0 8px; }}\n\
         h1 {{ font-size: clamp(1.6rem, 3.2vw, 2.4rem); line-height: 1.2; margin: 0 0 14px; color: var(--text-primary); }}\n\
         h2 {{ font-size: clamp(1.25rem, 2.2vw, 1.6rem); line-height: 1.3; margin: 0 0 12px; color: var(--text-primary); }}\n\
         h3 {{ font-size: 1.05rem; line-height: 1.35; margin: 0 0 8px; color: var(--text-primary); }}\n\
         .lede {{ color: var(--text-secondary); max-width: 72ch; margin: 0 0 20px; font-size: 0.98rem; }}\n\
         .muted {{ color: var(--text-muted); font-size: 0.88rem; }}\n\
         .actions {{ display: flex; flex-wrap: wrap; gap: 12px; margin: 18px 0 0; }}\n\
         .button {{ min-height: 44px; min-width: 44px; padding: 10px 18px; display: inline-flex; align-items: center; justify-content: center; border-radius: 6px; border: 1px solid var(--accent); background: var(--accent); color: var(--accent-ink); font-weight: 700; font-size: 0.9rem; text-decoration: none; cursor: pointer; font-family: inherit; }}\n\
         .button.secondary {{ background: var(--bg-elev); color: var(--text-primary); border-color: var(--border-subtle); }}\n\
         .button.secondary:hover {{ border-color: var(--accent); color: var(--accent); }}\n\
         .grid {{ display: grid; grid-template-columns: repeat(auto-fill, minmax(280px, 1fr)); gap: 18px; }}\n\
         .card {{ background: var(--bg-surface); border: 1px solid var(--border-subtle); border-radius: 8px; padding: 16px; display: flex; flex-direction: column; gap: 10px; }}\n\
         .card:hover {{ border-color: var(--accent); }}\n\
         .card-meta {{ display: flex; flex-wrap: wrap; gap: 8px; font-size: 0.78rem; color: var(--text-muted); }}\n\
         .badge {{ display: inline-block; padding: 2px 8px; border-radius: 4px; background: var(--bg-elev); border: 1px solid var(--border-subtle); color: var(--accent); font-size: 0.75rem; font-weight: 700; }}\n\
         .badge.live {{ color: var(--green); border-color: var(--green); }}\n\
         .pills {{ display: flex; flex-wrap: wrap; gap: 8px; margin: 0 0 24px; }}\n\
         .pills a {{ min-height: 44px; padding: 8px 14px; display: inline-flex; align-items: center; background: var(--bg-surface); border: 1px solid var(--border-subtle); border-radius: 6px; text-decoration: none; color: var(--text-secondary); font-size: 0.85rem; }}\n\
         .pills a:hover {{ border-color: var(--accent); color: var(--accent); }}\n\
         .group-block {{ margin-bottom: 28px; }}\n\
         details.group {{ background: var(--bg-surface); border: 1px solid var(--border-subtle); border-radius: 8px; padding: 12px 16px; }}\n\
         details.group > summary {{ min-height: 44px; display: flex; align-items: center; cursor: pointer; font-weight: 700; color: var(--accent); list-style: none; }}\n\
         details.group[open] > summary {{ margin-bottom: 16px; border-bottom: 1px solid var(--border-subtle); padding-bottom: 10px; }}\n\
         .poster-img {{ width: 100%; border-radius: 6px; border: 1px solid var(--border-subtle); background: var(--bg-ground); }}\n\
         .code-block {{ background: var(--bg-elev); border: 1px solid var(--border-subtle); border-radius: 6px; padding: 14px 16px; overflow-x: auto; color: var(--green); font-size: 0.88rem; margin: 12px 0; }}\n\
         .code-block.before {{ color: var(--coral); border-color: var(--coral); }}\n\
         .playground-textarea {{ width: 100%; min-height: 160px; background: var(--bg-elev); color: var(--text-primary); border: 1px solid var(--border-subtle); border-radius: 6px; padding: 12px; font-family: inherit; font-size: 0.88rem; }}\n\
         .notice {{ background: var(--bg-elev); border-left: 3px solid var(--accent); padding: 10px 14px; border-radius: 4px; color: var(--text-secondary); font-size: 0.86rem; margin: 12px 0; }}\n\
         .math-box {{ background: var(--bg-surface); border: 1px solid var(--border-subtle); border-radius: 8px; padding: 18px; overflow-x: auto; margin: 16px 0; color: var(--blue); }}\n\
         .proof-tree {{ list-style: decimal; margin: 14px 0; padding: 14px 18px 14px 36px; background: var(--bg-surface); border: 1px solid var(--border-subtle); border-radius: 8px; display: grid; gap: 10px; }}\n\
         .proof-tree li {{ color: var(--text-secondary); padding-left: 6px; border-left: 2px solid var(--accent); }}\n\
         .meta-grid {{ display: grid; grid-template-columns: repeat(auto-fit, minmax(240px, 1fr)); gap: 14px; margin: 16px 0; }}\n\
         .meta-item {{ background: var(--bg-surface); border: 1px solid var(--border-subtle); border-radius: 6px; padding: 14px; }}\n\
         .meta-item dt {{ color: var(--accent); font-size: 0.78rem; font-weight: 700; text-transform: uppercase; margin-bottom: 6px; }}\n\
         .meta-item dd {{ margin: 0; color: var(--text-secondary); font-size: 0.9rem; overflow-wrap: anywhere; }}\n\
         .sim-stage {{ position: relative; background: var(--bg-surface); border: 1px solid var(--border-subtle); border-radius: 8px; overflow: hidden; margin: 16px 0; }}\n\
         .sim-stage-wrap {{ outline: none; border-radius: 8px; }}\n\
         .sim-stage-wrap:focus-visible, [data-sim-root]:focus-visible, canvas:focus-visible, .sim-controls button:focus-visible, .sim-controls select:focus-visible, .touch-pad button:focus-visible {{ outline: 2px solid var(--accent); outline-offset: 2px; }}\n\
         .sim-stage canvas {{ width: 100%; aspect-ratio: 16 / 9; background: var(--bg-ground); touch-action: none; user-select: none; -webkit-user-select: none; }}\n\
         .sim-poster {{ position: absolute; inset: 0; display: flex; align-items: center; justify-content: center; background: var(--bg-ground); }}\n\
         .sim-poster[hidden] {{ display: none; }}\n\
         .sim-controls {{ display: flex; flex-wrap: wrap; align-items: center; gap: 10px; margin: 14px 0; max-width: 100%; min-width: 0; }}\n\
         .sim-controls button, .sim-controls select {{ min-height: 44px; max-width: 100%; min-width: 0; padding: 8px 14px; background: var(--bg-elev); color: var(--text-primary); border: 1px solid var(--border-subtle); border-radius: 6px; font-family: inherit; font-size: 0.88rem; cursor: pointer; }}\n\
         .sim-controls input[type=\"text\"] {{ flex: 1 1 280px; min-height: 44px; min-width: 0; max-width: 100%; padding: 8px 12px; background: var(--bg-elev); color: var(--text-primary); border: 1px solid var(--border-subtle); border-radius: 6px; font-family: inherit; font-size: 0.88rem; }}\n\
         .sim-controls button[aria-pressed=\"true\"] {{ border-color: var(--accent); color: var(--accent); }}\n\
         .sim-controls label {{ color: var(--text-muted); font-size: 0.85rem; }}\n\
         .sim-export-bar {{ display: flex; flex-wrap: wrap; align-items: center; gap: 10px; margin: 10px 0 14px; padding: 8px 12px; background: var(--bg-surface); border: 1px solid var(--border-subtle); border-radius: 6px; max-width: 100%; min-width: 0; }}\n\
         .sim-export-bar label {{ color: var(--text-muted); font-size: 0.84rem; }}\n\
         .sim-export-bar select, .sim-export-bar button {{ min-height: 44px; min-width: 44px; max-width: 100%; padding: 8px 12px; background: var(--bg-elev); color: var(--text-primary); border: 1px solid var(--border-subtle); border-radius: 6px; font-family: inherit; font-size: 0.86rem; cursor: pointer; }}\n\
         .sim-export-bar button {{ border-color: var(--accent); color: var(--accent); font-weight: 700; }}\n\
         .sim-export-bar button.mp4-cancel {{ border-color: var(--coral); color: var(--coral); }}\n\
         .sim-export-bar button[hidden], .sim-export-bar progress[hidden] {{ display: none; }}\n\
         .sim-export-bar progress.mp4-progress {{ flex: 1 1 160px; min-width: 120px; max-width: 100%; height: 10px; accent-color: var(--accent); background: var(--bg-elev); border: 1px solid var(--border-subtle); border-radius: 999px; overflow: hidden; }}\n\
         .sim-export-bar button:focus-visible, .sim-export-bar select:focus-visible {{ outline: 2px solid var(--accent); outline-offset: 2px; }}\n\
         .sim-export-bar output {{ color: var(--text-secondary); font-size: 0.82rem; }}\n\
         details.mp4-burnins {{ display: inline-flex; flex-direction: column; gap: 8px; max-width: 100%; }}\n\
         details.mp4-burnins > summary {{ min-height: 44px; min-width: 44px; padding: 8px 12px; display: inline-flex; align-items: center; background: var(--bg-elev); color: var(--text-secondary); border: 1px solid var(--border-subtle); border-radius: 6px; font-size: 0.84rem; font-weight: 700; cursor: pointer; list-style: none; }}\n\
         details.mp4-burnins > summary:hover, details.mp4-burnins > summary:focus-visible {{ border-color: var(--accent); color: var(--accent); outline: 2px solid var(--accent); outline-offset: 2px; }}\n\
         .mp4-burnin-panel {{ display: flex; flex-wrap: wrap; align-items: center; gap: 10px; padding: 8px 10px; background: var(--bg-ground); border: 1px solid var(--border-subtle); border-radius: 6px; max-width: 100%; }}\n\
         .mp4-burnin-checks {{ display: flex; flex-wrap: wrap; align-items: center; gap: 10px; }}\n\
         .mp4-burn-opt {{ display: inline-flex; align-items: center; gap: 6px; min-height: 44px; }}\n\
         .mp4-burn-opt input[type=\"checkbox\"] {{ width: 20px; height: 20px; accent-color: var(--accent); cursor: pointer; margin: 0; }}\n\
         .mp4-burn-opt label {{ color: var(--text-secondary); font-size: 0.82rem; cursor: pointer; min-height: 44px; display: inline-flex; align-items: center; }}\n\
         .sim-stage canvas[data-notebook-preset] {{ aspect-ratio: auto; max-height: 460px; object-fit: contain; }}\n\
         .sim-stage canvas.nb-pan, .nb-pan {{ touch-action: pan-y; }}\n\
         .sim-stage canvas.nb-brush, .nb-brush {{ touch-action: none; }}\n\
         .nb-controls button {{ min-height: 44px; min-width: 44px; }}\n\
         [data-notebook-stage] label {{ min-height: 44px; min-width: 44px; display: inline-flex; align-items: center; color: var(--text-secondary); font-size: 0.85rem; font-weight: 700; }}\n\
         input[data-nb-share] {{ width: 100%; max-width: 100%; min-width: 44px; min-height: 44px; padding: 8px 12px; background: var(--bg-elev); color: var(--text-secondary); border: 1px solid var(--border-subtle); border-radius: 6px; font-family: inherit; font-size: 0.84rem; }}\n\
         .nb-field-label {{ display: inline-flex; align-items: center; min-height: 44px; font-size: 0.82rem; font-weight: 600; color: var(--text-secondary); }}\n\
         .nb-md-editor-wrap {{ display: flex; flex-direction: column; gap: 6px; }}\n\
         .nb-df-toolbar {{ display: flex; flex-direction: column; gap: 6px; margin-bottom: 10px; }}\n\
         .nb-colab-shell {{ display: grid; grid-template-columns: minmax(0, 1fr); gap: 14px; min-width: 0; max-width: 100%; }}\n\
         .nb-toolbar {{ position: sticky; top: 0; z-index: 20; display: flex; flex-wrap: wrap; align-items: center; gap: 8px; padding: 10px 12px; background: var(--bg-surface); border: 1px solid var(--border-subtle); border-radius: 8px; max-width: 100%; }}\n\
         .nb-toolbar button, .nb-file-menu > summary {{ min-height: 44px; min-width: 44px; padding: 8px 12px; display: inline-flex; align-items: center; justify-content: center; background: var(--bg-elev); color: var(--text-primary); border: 1px solid var(--border-subtle); border-radius: 6px; font-family: inherit; font-size: 0.82rem; font-weight: 700; cursor: pointer; list-style: none; }}\n\
         .nb-toolbar button:hover, .nb-file-menu > summary:hover {{ border-color: var(--accent); color: var(--accent); }}\n\
         .nb-file-menu {{ position: relative; }}\n\
         .nb-file-dropdown {{ display: flex; flex-wrap: wrap; gap: 6px; margin-top: 8px; padding: 8px; background: var(--bg-ground); border: 1px solid var(--border-subtle); border-radius: 6px; }}\n\
         .nb-runtime-pill {{ padding: 6px 10px; border-radius: 6px; background: var(--bg-elev); border: 1px solid var(--border-subtle); color: var(--green); font-size: 0.78rem; font-weight: 700; margin-left: auto; max-width: 100%; overflow-wrap: anywhere; }}\n\
         .nb-workspace {{ display: flex; flex-wrap: wrap; gap: 16px; align-items: flex-start; min-width: 0; max-width: 100%; }}\n\
         .nb-sidebar {{ flex: 0 1 260px; min-width: 0; max-width: 100%; background: var(--bg-surface); border: 1px solid var(--border-subtle); border-radius: 8px; padding: 12px; display: grid; gap: 10px; }}\n\
         .nb-sidebar[hidden], .nb-sidebar-panel[hidden], .nb-stale-badge[hidden], .nb-cell-error[hidden], .nb-md-preview[hidden], .nb-md-editor-wrap[hidden], .nb-param-form[hidden], .nb-param-code[hidden], .nb-cell-body[hidden], .nb-cell-output[hidden] {{ display: none; }}\n\
         .nb-sidebar-tabs {{ display: flex; flex-wrap: wrap; gap: 6px; }}\n\
         .nb-sidebar-tabs button {{ min-height: 44px; min-width: 44px; flex: 1 1 90px; padding: 6px 10px; background: var(--bg-elev); color: var(--text-primary); border: 1px solid var(--border-subtle); border-radius: 6px; font-family: inherit; font-size: 0.8rem; font-weight: 700; cursor: pointer; }}\n\
         .nb-sidebar-tabs button[aria-pressed=\"true\"] {{ border-color: var(--accent); color: var(--accent); }}\n\
         .nb-sidebar-panel ol {{ margin: 0; padding-left: 18px; display: grid; gap: 4px; }}\n\
         .nb-sidebar-panel a {{ min-height: 44px; display: inline-flex; align-items: center; font-size: 0.82rem; }}\n\
         .nb-vars-dl {{ margin: 0; display: grid; gap: 4px; font-size: 0.8rem; }}\n\
         .nb-vars-dl dt {{ color: var(--accent); font-weight: 700; }}\n\
         .nb-vars-dl dd {{ margin: 0 0 6px; color: var(--text-secondary); overflow-wrap: anywhere; }}\n\
         .nb-cell-stream {{ flex: 1 1 520px; min-width: 0; max-width: 100%; display: grid; grid-template-columns: minmax(0, 1fr); gap: 14px; }}\n\
         .nb-cell {{ background: var(--bg-surface); border: 1px solid var(--border-subtle); border-left: 3px solid var(--border-subtle); border-radius: 8px; padding: 14px; display: grid; grid-template-columns: minmax(0, 1fr); gap: 10px; min-width: 0; max-width: 100%; margin: 0; }}\n\
         .nb-cell.is-focused {{ border-left-color: var(--accent); }}\n\
         .nb-cell-header {{ display: flex; flex-wrap: wrap; align-items: center; justify-content: space-between; gap: 8px; border-bottom: 1px solid var(--border-subtle); padding-bottom: 8px; min-width: 0; }}\n\
         .nb-cell-gutter {{ display: inline-flex; align-items: center; gap: 6px; }}\n\
         .nb-run-btn {{ min-height: 44px; min-width: 44px; padding: 6px 10px; background: var(--bg-elev); color: var(--accent); border: 1px solid var(--accent); border-radius: 6px; font-family: inherit; font-size: 0.82rem; font-weight: 700; cursor: pointer; }}\n\
         .nb-stale-badge {{ padding: 2px 8px; border-radius: 4px; background: var(--bg-elev); border: 1px solid var(--coral); color: var(--coral); font-size: 0.74rem; font-weight: 700; }}\n\
         .nb-cell-title {{ margin: 0; font-size: 0.96rem; color: var(--text-primary); flex: 1 1 140px; min-width: 0; overflow-wrap: anywhere; }}\n\
         .nb-cell-actions {{ display: flex; flex-wrap: wrap; gap: 6px; align-items: center; }}\n\
         .nb-cell-actions button {{ min-height: 44px; min-width: 44px; padding: 6px 10px; background: var(--bg-elev); color: var(--text-secondary); border: 1px solid var(--border-subtle); border-radius: 6px; font-family: inherit; font-size: 0.78rem; font-weight: 700; cursor: pointer; }}\n\
         .nb-cell-actions button:hover {{ border-color: var(--accent); color: var(--accent); }}\n\
         .nb-cell-body, .nb-cell-output {{ display: grid; grid-template-columns: minmax(0, 1fr); gap: 10px; min-width: 0; max-width: 100%; }}\n\
         .nb-cell-footer {{ margin: 0; padding-top: 6px; border-top: 1px solid var(--border-subtle); color: var(--text-muted); font-size: 0.78rem; overflow-wrap: anywhere; }}\n\
         .nb-cell-error {{ display: flex; flex-wrap: wrap; align-items: center; justify-content: space-between; gap: 10px; padding: 10px 12px; background: var(--bg-elev); border: 1px solid var(--coral); border-left: 3px solid var(--coral); border-radius: 6px; color: var(--coral); font-size: 0.84rem; }}\n\
         .nb-cell-error button {{ min-height: 44px; min-width: 44px; padding: 8px 12px; background: var(--coral); color: var(--accent-ink); border: 1px solid var(--coral); border-radius: 6px; font-family: inherit; font-weight: 700; cursor: pointer; }}\n\
         .nb-param-toggle {{ display: flex; flex-wrap: wrap; gap: 6px; }}\n\
         .nb-param-toggle button {{ min-height: 44px; min-width: 44px; padding: 6px 12px; background: var(--bg-elev); color: var(--text-secondary); border: 1px solid var(--border-subtle); border-radius: 6px; font-family: inherit; font-size: 0.82rem; font-weight: 700; cursor: pointer; }}\n\
         .nb-param-toggle button[aria-pressed=\"true\"] {{ border-color: var(--accent); color: var(--accent); }}\n\
         .nb-param-form {{ display: grid; grid-template-columns: repeat(auto-fit, minmax(220px, 1fr)); gap: 12px; padding: 12px; background: var(--bg-elev); border: 1px solid var(--border-subtle); border-radius: 6px; min-width: 0; }}\n\
         .nb-param-field {{ display: grid; grid-template-columns: minmax(0, 1fr); gap: 4px; min-width: 0; }}\n\
         .nb-param-field select {{ min-height: 44px; width: 100%; max-width: 100%; min-width: 0; padding: 8px 10px; background: var(--bg-surface); color: var(--text-primary); border: 1px solid var(--border-subtle); border-radius: 6px; font-family: inherit; font-size: 0.84rem; }}\n\
         .nb-param-field input[type=\"range\"] {{ min-height: 44px; margin: 0; }}\n\
         .nb-param-readout {{ color: var(--accent); margin-left: 4px; }}\n\
         .nb-param-code {{ display: grid; grid-template-columns: minmax(0, 1fr); gap: 8px; min-width: 0; }}\n\
         .nb-code-preview {{ margin: 0; padding: 12px; background: var(--bg-ground); border: 1px solid var(--border-subtle); border-radius: 6px; overflow-x: auto; font-size: 0.82rem; line-height: 1.5; }}\n\
         .tok-kw {{ color: var(--accent); font-weight: 700; }}\n\
         .tok-ident {{ color: var(--text-primary); }}\n\
         .tok-num {{ color: var(--green); }}\n\
         .tok-op {{ color: var(--blue); }}\n\
         .tok-cmt {{ color: var(--text-muted); }}\n\
         .nb-kpi-grid {{ display: grid; grid-template-columns: repeat(auto-fit, minmax(120px, 1fr)); gap: 10px; }}\n\
         .nb-kpi-card {{ background: var(--bg-elev); border: 1px solid var(--border-subtle); border-radius: 6px; padding: 10px 12px; display: grid; gap: 4px; }}\n\
         .nb-kpi-label {{ color: var(--text-muted); font-size: 0.72rem; text-transform: uppercase; }}\n\
         .nb-kpi-card strong {{ color: var(--accent); font-size: 0.92rem; }}\n\
         .nb-df-toolbar input[type=\"search\"] {{ width: 100%; max-width: 100%; min-width: 0; min-height: 44px; padding: 8px 12px; background: var(--bg-elev); color: var(--text-primary); border: 1px solid var(--border-subtle); border-radius: 6px; font-family: inherit; font-size: 0.84rem; }}\n\
         .nb-sort-btn {{ min-height: 44px; min-width: 44px; padding: 6px 10px; background: var(--bg-elev); color: var(--accent); border: 1px solid var(--border-subtle); border-radius: 6px; font-family: inherit; font-size: 0.78rem; font-weight: 700; cursor: pointer; }}\n\
         @media (max-width: 640px) {{\n\
           [data-notebook-stage] .table-scroll table {{ width: 100%; table-layout: fixed; border-collapse: collapse; font-size: 0.74rem; overflow-wrap: anywhere; }}\n\
           [data-notebook-stage] .table-scroll .nb-sort-btn {{ width: 100%; padding: 6px 2px; font-size: 0.72rem; overflow-wrap: anywhere; }}\n\
         }}\n\
         .nb-md-preview {{ color: var(--text-secondary); font-size: 0.9rem; line-height: 1.6; }}\n\
         .nb-md-preview p {{ margin: 0 0 8px; }}\n\
         .nb-md-preview code {{ padding: 1px 5px; background: var(--bg-elev); border-radius: 4px; color: var(--green); }}\n\
         .touch-pad {{ display: flex; flex-wrap: wrap; align-items: center; justify-content: space-between; gap: 12px; margin: 10px 0; padding: 10px 12px; background: var(--bg-surface); border: 1px solid var(--border-subtle); border-radius: 8px; max-width: 100%; }}\n\
         .touch-dpad {{ display: grid; grid-template-columns: repeat(3, minmax(48px, 58px)); grid-template-rows: repeat(2, 48px); gap: 6px; }}\n\
         .touch-up {{ grid-column: 2; grid-row: 1; }}\n\
         .touch-left {{ grid-column: 1; grid-row: 2; }}\n\
         .touch-down {{ grid-column: 2; grid-row: 2; }}\n\
         .touch-right {{ grid-column: 3; grid-row: 2; }}\n\
         .touch-actions {{ display: flex; align-items: center; gap: 10px; }}\n\
         .touch-pad button {{ min-width: 48px; min-height: 48px; padding: 6px 4px; background: var(--bg-elev); color: var(--text-primary); border: 1px solid var(--border-subtle); border-radius: 8px; font-family: inherit; font-size: 0.76rem; font-weight: 700; cursor: pointer; touch-action: none; user-select: none; -webkit-user-select: none; -webkit-touch-callout: none; }}\n\
         .touch-pad button.touch-fire {{ min-width: 76px; min-height: 64px; border-color: var(--accent); color: var(--accent); }}\n\
         .touch-pad button.is-active, .touch-pad button:active {{ background: var(--accent); color: var(--accent-ink); border-color: var(--accent); }}\n\
         .sim-stage-wrap:fullscreen, .sim-stage-wrap.is-fullscreen {{ position: fixed; inset: 0; width: 100vw; height: 100dvh; max-width: none; margin: 0; padding: 10px; z-index: 9999; background: var(--bg-ground); border-radius: 0; display: flex; flex-direction: column; align-items: center; justify-content: space-between; gap: 8px; overflow: hidden; }}\n\
         .sim-stage-wrap:fullscreen .sim-controls, .sim-stage-wrap.is-fullscreen .sim-controls {{ order: 1; margin: 0; justify-content: center; flex-shrink: 0; }}\n\
         .sim-stage-wrap:fullscreen .sim-readouts, .sim-stage-wrap.is-fullscreen .sim-readouts {{ order: 2; padding: 6px 12px; font-size: 0.78rem; gap: 12px; flex-shrink: 0; width: 100%; justify-content: center; }}\n\
         .sim-stage-wrap:fullscreen .sim-stage, .sim-stage-wrap.is-fullscreen .sim-stage {{ order: 3; flex: 1 1 auto; min-height: 0; width: 100%; margin: 0; container-type: size; display: flex; align-items: center; justify-content: center; }}\n\
         .sim-stage-wrap:fullscreen .sim-stage canvas, .sim-stage-wrap.is-fullscreen .sim-stage canvas {{ width: min(100cqw, calc(100cqh * 16 / 9)); height: auto; max-width: 100%; max-height: 100%; aspect-ratio: 16 / 9; }}\n\
         .sim-stage-wrap:fullscreen .touch-pad, .sim-stage-wrap.is-fullscreen .touch-pad {{ order: 4; flex-shrink: 0; width: 100%; max-width: 560px; margin: 0; background: color-mix(in srgb, var(--bg-surface) 88%, transparent); }}\n\
         .sim-stage-wrap:fullscreen .kbd-legend, .sim-stage-wrap.is-fullscreen .kbd-legend, .sim-stage-wrap:fullscreen .sim-export-bar, .sim-stage-wrap.is-fullscreen .sim-export-bar {{ display: none; }}\n\
         @media (orientation: landscape) and (max-height: 520px) {{\n\
           .sim-stage-wrap:fullscreen .sim-readouts, .sim-stage-wrap.is-fullscreen .sim-readouts {{ display: none; }}\n\
           .sim-stage-wrap:fullscreen .touch-pad, .sim-stage-wrap.is-fullscreen .touch-pad {{ position: fixed; left: 12px; right: 12px; bottom: 10px; max-width: none; width: auto; padding: 0; background: transparent; border-color: transparent; pointer-events: none; z-index: 10; }}\n\
           .sim-stage-wrap:fullscreen .touch-pad button, .sim-stage-wrap.is-fullscreen .touch-pad button {{ pointer-events: auto; background: color-mix(in srgb, var(--bg-elev) 72%, transparent); }}\n\
         }}\n\
         .kbd-legend {{ display: flex; flex-wrap: wrap; gap: 12px; margin: 12px 0; font-size: 0.84rem; color: var(--text-secondary); align-items: center; }}\n\
         kbd {{ display: inline-block; padding: 2px 7px; border-radius: 4px; background: var(--bg-elev); border: 1px solid var(--border-subtle); color: var(--accent); font-family: inherit; font-size: 0.8rem; font-weight: 700; }}\n\
         .sim-readouts {{ display: flex; flex-wrap: wrap; gap: 18px; padding: 12px 16px; background: var(--bg-surface); border: 1px solid var(--border-subtle); border-radius: 6px; font-size: 0.86rem; color: var(--text-secondary); }}\n\
         .sim-readouts p {{ margin: 0; }}\n\
         .sim-readouts span {{ color: var(--green); font-weight: 700; }}\n\
         details.share-menu {{ display: inline-block; margin: 10px 0 16px; }}\n\
         details.share-menu > summary {{ min-height: 44px; padding: 8px 14px; display: inline-flex; align-items: center; background: var(--bg-elev); border: 1px solid var(--border-subtle); border-radius: 6px; color: var(--text-secondary); cursor: pointer; font-size: 0.85rem; }}\n\
         .share-links {{ display: flex; flex-wrap: wrap; gap: 8px; margin-top: 8px; }}\n\
         .share-links a {{ min-height: 44px; padding: 8px 12px; display: inline-flex; align-items: center; background: var(--bg-surface); border: 1px solid var(--border-subtle); border-radius: 6px; font-size: 0.84rem; text-decoration: none; }}\n\
         footer.share-brand {{ border-top: 1px solid var(--border-subtle); background: var(--bg-surface); padding: 24px 0; margin-top: 48px; }}\n\
         .share-brand-inner {{ display: flex; flex-wrap: wrap; align-items: center; justify-content: space-between; gap: 16px; }}\n\
         .share-brand-logo img {{ height: 32px; width: auto; }}\n\
         .share-brand-links {{ display: flex; flex-wrap: wrap; gap: 10px; }}\n\
         .share-brand-links a {{ min-height: 44px; padding: 8px 12px; display: inline-flex; align-items: center; border: 1px solid var(--border-subtle); border-radius: 6px; font-size: 0.84rem; text-decoration: none; color: var(--text-secondary); }}\n\
         .share-brand-links a:hover {{ border-color: var(--accent); color: var(--accent); }}\n\
         .studio-grid {{ display: grid; grid-template-columns: minmax(290px, 360px) minmax(0, 1fr); gap: 20px; align-items: start; }}\n\
         .studio-grid > * {{ min-width: 0; max-width: 100%; }}\n\
         @media (max-width: 900px) {{ .studio-grid {{ grid-template-columns: minmax(0, 1fr); }} }}\n\
         .table-scroll {{ width: 100%; max-width: 100%; overflow-x: auto; }}\n\
         .studio-pane {{ background: var(--bg-surface); border: 1px solid var(--border-subtle); border-radius: 8px; padding: 16px; display: grid; grid-template-columns: minmax(0, 1fr); gap: 14px; min-width: 0; max-width: 100%; overflow-wrap: anywhere; }}\n\
         .studio-pane h2, .studio-pane h3 {{ overflow-wrap: anywhere; }}\n\
         .studio-field {{ display: grid; grid-template-columns: minmax(0, 1fr); gap: 4px; font-size: 0.85rem; min-width: 0; }}\n\
         .studio-field label {{ color: var(--text-secondary); font-weight: 700; display: flex; justify-content: space-between; gap: 8px; }}\n\
         .studio-field select, .studio-field button {{ min-height: 44px; padding: 8px 12px; background: var(--bg-elev); color: var(--text-primary); border: 1px solid var(--border-subtle); border-radius: 6px; font-family: inherit; font-size: 0.86rem; cursor: pointer; width: 100%; max-width: 100%; min-width: 0; }}\n\
         .studio-field select:focus-visible, .studio-field button:focus-visible, .studio-slider:focus-visible {{ outline: 2px solid var(--accent); outline-offset: 2px; }}\n\
         .studio-slider {{ width: 100%; max-width: 100%; min-width: 0; min-height: 44px; accent-color: var(--accent); cursor: pointer; margin: 0; }}\n\
         .studio-workbench {{ display: grid; grid-template-columns: minmax(0, 1fr); gap: 10px; border-top: 1px solid var(--border-subtle); padding-top: 12px; min-width: 0; overflow-wrap: anywhere; }}\n\
         [data-studio-brain-sha], [data-studio-brain-status] {{ overflow-wrap: anywhere; word-break: break-word; }}\n\
         .studio-btn-row {{ display: flex; flex-wrap: wrap; gap: 8px; }}\n\
         .studio-btn-row button {{ min-height: 44px; padding: 8px 12px; background: var(--bg-elev); color: var(--text-primary); border: 1px solid var(--border-subtle); border-radius: 6px; font-family: inherit; font-size: 0.84rem; cursor: pointer; }}\n\
         .studio-btn-row button[aria-pressed=\"true\"] {{ border-color: var(--accent); color: var(--accent); font-weight: 700; }}\n\
         .studio-btn-row button:disabled {{ opacity: 0.45; cursor: not-allowed; }}\n\
         .contract-table-wrap {{ width: 100%; max-width: 100%; overflow-x: auto; }}\n\
         .contract-table {{ width: 100%; border-collapse: collapse; margin: 12px 0; font-size: 0.84rem; }}\n\
         .studio-grid .code-block {{ max-width: 100%; white-space: pre-wrap; overflow-wrap: anywhere; }}\n\
         main.game-page {{ padding: 12px 0 40px; }}\n\
         .game-hero {{ margin-bottom: 10px; }}\n\
         .game-hero h1 {{ font-size: clamp(1.35rem, 2.5vw, 1.85rem); margin-bottom: 6px; }}\n\
         .game-hero h2 {{ font-size: clamp(1.1rem, 1.8vw, 1.35rem); margin-bottom: 6px; }}\n\
         .game-hero .lede {{ margin-bottom: 6px; font-size: 0.88rem; line-height: 1.4; }}\n\
         .game-hero details.share-menu {{ margin: 0 0 6px; }}\n\
         .game-stage-wrap {{ max-width: 680px; margin: 0 auto; }}\n\
         .game-stage-wrap .sim-stage {{ margin: 6px 0; }}\n\
         .game-stage-wrap .sim-controls {{ margin: 6px 0; }}\n\
         .game-stage-wrap .kbd-legend {{ margin: 4px 0; font-size: 0.78rem; gap: 4px 8px; }}\n\
         .studio-grid #sim .sim-stage {{ margin: 6px 0; }}\n\
         .studio-grid #sim .sim-stage canvas {{ max-height: 332px; width: auto; max-width: 100%; margin: 0 auto; }}\n\
         .studio-grid #sim .sim-controls {{ margin: 6px 0; }}\n\
         .studio-grid #sim .sim-readouts {{ padding: 8px 12px; gap: 6px 14px; font-size: 0.82rem; }}\n\
         .studio-grid #sim .kbd-legend {{ margin: 4px 0; font-size: 0.78rem; gap: 4px 8px; }}\n\
         .contract-table th, .contract-table td {{ padding: 8px 10px; border-bottom: 1px solid var(--border-subtle); text-align: left; vertical-align: middle; }}\n\
         .contract-table th {{ color: var(--accent); font-size: 0.78rem; text-transform: uppercase; }}\n\
         .contract-table button {{ min-height: 44px; min-width: 88px; padding: 6px 10px; background: var(--bg-elev); color: var(--text-primary); border: 1px solid var(--border-subtle); border-radius: 6px; font-family: inherit; cursor: pointer; }}\n\
         .contract-table button[aria-pressed=\"true\"] {{ border-color: var(--coral); color: var(--coral); }}\n\
         .contract-table button:disabled {{ opacity: 0.4; cursor: not-allowed; }}\n\
         @media (max-width: 640px) {{\n\
           .contract-table {{ table-layout: fixed; font-size: 0.76rem; }}\n\
           .contract-table th, .contract-table td {{ padding: 6px 4px; overflow-wrap: anywhere; word-break: break-word; }}\n\
           .contract-table th:nth-child(1), .contract-table td:nth-child(1) {{ width: 38%; }}\n\
           .contract-table th:nth-child(2), .contract-table td:nth-child(2) {{ width: 16%; }}\n\
           .contract-table th:nth-child(3), .contract-table td:nth-child(3) {{ width: 22%; }}\n\
           .contract-table th:nth-child(4), .contract-table td:nth-child(4) {{ width: 24%; }}\n\
           .contract-table button {{ min-width: 0; width: 100%; max-width: 100%; padding: 6px 4px; font-size: 0.75rem; }}\n\
         }}\n\
         details.apr-editor {{ background: var(--bg-surface); border: 1px solid var(--border-subtle); border-radius: 8px; padding: 12px 16px; margin: 16px 0; }}\n\
         details.apr-editor > summary {{ min-height: 44px; display: flex; align-items: center; cursor: pointer; font-weight: 700; color: var(--accent); list-style: none; }}\n\
         details.apr-editor[open] > summary {{ margin-bottom: 12px; border-bottom: 1px solid var(--border-subtle); padding-bottom: 10px; }}\n\
         .apr-editor-body {{ display: grid; gap: 10px; }}\n\
         .apr-editor-body label {{ color: var(--text-secondary); font-size: 0.85rem; font-weight: 700; }}\n\
         textarea[data-apr-spec] {{ width: 100%; max-width: 100%; min-width: 0; min-height: 140px; background: var(--bg-elev); color: var(--text-primary); border: 1px solid var(--border-subtle); border-radius: 6px; padding: 12px; font-family: inherit; font-size: 0.86rem; }}\n\
         .apr-editor-actions {{ display: flex; flex-wrap: wrap; gap: 10px; align-items: center; }}\n\
         button[data-apr-fix] {{ min-height: 44px; min-width: 44px; padding: 10px 16px; background: var(--accent); color: var(--accent-ink); border: 1px solid var(--accent); border-radius: 6px; font-family: inherit; font-size: 0.88rem; font-weight: 700; cursor: pointer; }}\n\
         input[data-apr-share-url] {{ width: 100%; max-width: 100%; min-width: 0; min-height: 44px; padding: 8px 12px; background: var(--bg-elev); color: var(--text-secondary); border: 1px solid var(--border-subtle); border-radius: 6px; font-family: inherit; font-size: 0.84rem; }}\n\
         details.apr-editor > summary:focus-visible, textarea[data-apr-spec]:focus-visible, button[data-apr-fix]:focus-visible, input[data-apr-share-url]:focus-visible {{ outline: 2px solid var(--accent); outline-offset: 2px; }}\n\
         .touch-pad button.touch-flag {{ min-width: 64px; border-color: var(--blue); color: var(--blue); }}\n\
         .sim-stage-wrap:fullscreen details.apr-editor, .sim-stage-wrap.is-fullscreen details.apr-editor {{ display: none; }}\n\
         .maps-layout {{ display: grid; grid-template-columns: minmax(0, 1fr) minmax(280px, 360px); gap: 18px; align-items: start; outline: none; }}\n\
         .maps-layout > * {{ min-width: 0; max-width: 100%; }}\n\
         .maps-layout:focus-visible {{ outline: 2px solid var(--accent); outline-offset: 2px; }}\n\
         .maps-stage canvas {{ width: 100%; aspect-ratio: 12 / 7; background: var(--bg-ground); touch-action: none; user-select: none; -webkit-user-select: none; }}\n\
         .maps-dock {{ background: var(--bg-surface); border: 1px solid var(--border-subtle); border-radius: 8px; padding: 14px; display: grid; gap: 12px; min-width: 0; }}\n\
         .maps-year-group {{ display: flex; flex-wrap: wrap; align-items: center; gap: 8px; flex: 1 1 200px; min-width: 0; }}\n\
         .maps-year-group input[type=\"range\"] {{ flex: 1 1 140px; min-height: 44px; }}\n\
         .maps-table th button {{ min-height: 44px; min-width: 44px; padding: 6px 10px; background: var(--bg-elev); color: var(--accent); border: 1px solid var(--border-subtle); border-radius: 6px; font-family: inherit; font-size: 0.78rem; font-weight: 700; text-transform: uppercase; cursor: pointer; }}\n\
         .maps-disclosure {{ font-size: 0.82rem; line-height: 1.45; }}\n\
         @media (max-width: 820px) {{\n\
           .maps-layout {{ grid-template-columns: minmax(0, 1fr); }}\n\
           .maps-dock {{ border-radius: 12px 12px 8px 8px; border-top: 2px solid var(--accent); }}\n\
         }}\n\
         .css-radio {{ position: absolute; opacity: 0; width: 0; height: 0; margin: 0; pointer-events: none; }}\n\
         .facet-bar {{ display: flex; flex-wrap: wrap; gap: 8px; margin: 16px 0 22px; }}\n\
         .pill {{ min-height: 44px; min-width: 44px; padding: 8px 14px; display: inline-flex; align-items: center; background: var(--bg-surface); border: 1px solid var(--border-subtle); border-radius: 6px; text-decoration: none; color: var(--text-secondary); font-size: 0.85rem; cursor: pointer; }}\n\
         .pill:hover {{ border-color: var(--accent); color: var(--accent); }}\n\
         #fam-all:focus-visible ~ .facet-bar label[for=\"fam-all\"], #fam-linear:focus-visible ~ .facet-bar label[for=\"fam-linear\"], #fam-trees:focus-visible ~ .facet-bar label[for=\"fam-trees\"], #fam-clustering:focus-visible ~ .facet-bar label[for=\"fam-clustering\"], #fam-neural:focus-visible ~ .facet-bar label[for=\"fam-neural\"], #fam-timeseries:focus-visible ~ .facet-bar label[for=\"fam-timeseries\"], #fam-bayesian:focus-visible ~ .facet-bar label[for=\"fam-bayesian\"], #fam-nlp:focus-visible ~ .facet-bar label[for=\"fam-nlp\"] {{ outline: 2px solid var(--accent); outline-offset: 2px; }}\n\
         #fam-all:checked ~ .facet-bar label[for=\"fam-all\"], #fam-linear:checked ~ .facet-bar label[for=\"fam-linear\"], #fam-trees:checked ~ .facet-bar label[for=\"fam-trees\"], #fam-clustering:checked ~ .facet-bar label[for=\"fam-clustering\"], #fam-neural:checked ~ .facet-bar label[for=\"fam-neural\"], #fam-timeseries:checked ~ .facet-bar label[for=\"fam-timeseries\"], #fam-bayesian:checked ~ .facet-bar label[for=\"fam-bayesian\"], #fam-nlp:checked ~ .facet-bar label[for=\"fam-nlp\"] {{ border-color: var(--accent); background: var(--accent); color: var(--accent-ink); font-weight: 700; }}\n\
         #fam-linear:checked ~ .model-grid .model-card:not([data-family=\"linear\"]), #fam-trees:checked ~ .model-grid .model-card:not([data-family=\"trees\"]), #fam-clustering:checked ~ .model-grid .model-card:not([data-family=\"clustering\"]), #fam-neural:checked ~ .model-grid .model-card:not([data-family=\"neural\"]), #fam-timeseries:checked ~ .model-grid .model-card:not([data-family=\"timeseries\"]), #fam-bayesian:checked ~ .model-grid .model-card:not([data-family=\"bayesian\"]), #fam-nlp:checked ~ .model-grid .model-card:not([data-family=\"nlp\"]) {{ display: none; }}\n\
         .card-specs {{ display: grid; grid-template-columns: repeat(3, minmax(0, 1fr)); gap: 8px; margin: 4px 0; padding-top: 8px; border-top: 1px solid var(--border-subtle); font-size: 0.78rem; }}\n\
         .card-specs dt {{ color: var(--text-muted); text-transform: uppercase; font-size: 0.7rem; }}\n\
         .card-specs dd {{ margin: 2px 0 0; color: var(--text-primary); overflow-wrap: anywhere; }}\n\
         .card-actions {{ display: flex; flex-wrap: wrap; gap: 8px; margin-top: auto; padding-top: 8px; }}\n\
         .compare-table, .apr-tensor-table {{ width: 100%; border-collapse: collapse; margin: 12px 0; font-size: 0.82rem; }}\n\
         .compare-table th, .compare-table td, .apr-tensor-table th, .apr-tensor-table td {{ padding: 8px 10px; border-bottom: 1px solid var(--border-subtle); text-align: left; vertical-align: middle; }}\n\
         .compare-table thead th, .apr-tensor-table thead th {{ color: var(--accent); font-size: 0.75rem; text-transform: uppercase; white-space: nowrap; }}\n\
         .compare-table a {{ min-height: 44px; display: inline-flex; align-items: center; }}\n\
         .compare-table a[aria-current=\"page\"] {{ color: var(--green); font-weight: 700; }}\n\
         .breadcrumb {{ display: flex; flex-wrap: wrap; align-items: center; gap: 6px; font-size: 0.84rem; color: var(--text-muted); margin: 0 0 10px; }}\n\
         .breadcrumb a {{ min-height: 44px; display: inline-flex; align-items: center; }}\n\
         .model-hub-grid {{ display: grid; grid-template-columns: minmax(0, 1fr) minmax(290px, 360px); gap: 24px; align-items: start; margin-top: 18px; }}\n\
         .model-hub-grid > * {{ min-width: 0; max-width: 100%; }}\n\
         .model-hub-main {{ display: grid; grid-template-columns: minmax(0, 1fr); gap: 20px; }}\n\
         .model-hub-aside {{ position: sticky; top: 16px; display: grid; grid-template-columns: minmax(0, 1fr); gap: 18px; }}\n\
         @media (max-width: 900px) {{ .model-hub-grid {{ grid-template-columns: minmax(0, 1fr); }} .model-hub-aside {{ position: static; }} }}\n\
         .decision-card {{ background: var(--bg-surface); border: 1px solid var(--border-subtle); border-radius: 8px; padding: 16px; display: grid; gap: 12px; margin: 0; }}\n\
         .decision-grid {{ display: grid; grid-template-columns: repeat(auto-fit, minmax(220px, 1fr)); gap: 12px; margin: 0; }}\n\
         .decision-grid dt {{ color: var(--accent); font-size: 0.78rem; font-weight: 700; text-transform: uppercase; margin-bottom: 4px; }}\n\
         .decision-grid dd {{ margin: 0; color: var(--text-secondary); font-size: 0.88rem; }}\n\
         .pick-instead {{ display: flex; flex-wrap: wrap; align-items: center; gap: 8px; }}\n\
         .estimator-diagram {{ display: grid; grid-template-columns: repeat(auto-fit, minmax(150px, 1fr)); gap: 10px; }}\n\
         .est-step {{ background: var(--bg-surface); border: 1px solid var(--border-subtle); border-left: 3px solid var(--accent); border-radius: 6px; padding: 10px 12px; display: grid; gap: 4px; min-width: 0; }}\n\
         .est-head {{ color: var(--accent); font-size: 0.74rem; font-weight: 700; text-transform: uppercase; }}\n\
         .est-body {{ color: var(--text-primary); font-size: 0.84rem; overflow-wrap: anywhere; }}\n\
         .studio-sliders {{ display: grid; grid-template-columns: repeat(auto-fit, minmax(180px, 1fr)); gap: 12px; margin: 12px 0; padding: 12px; background: var(--bg-surface); border: 1px solid var(--border-subtle); border-radius: 8px; }}\n\
         .apr-bars {{ display: grid; gap: 8px; margin: 12px 0; }}\n\
         .apr-bar-row {{ display: grid; grid-template-columns: minmax(70px, 110px) minmax(0, 1fr) auto; align-items: center; gap: 10px; font-size: 0.82rem; color: var(--text-secondary); }}\n\
         .apr-bar-track {{ height: 10px; background: var(--bg-elev); border: 1px solid var(--border-subtle); border-radius: 4px; overflow: hidden; display: block; }}\n\
         .apr-bar-fill {{ height: 100%; background: var(--accent); display: block; }}\n\
         .worked-trace, .model-card-doc {{ background: var(--bg-surface); border: 1px solid var(--border-subtle); border-radius: 8px; padding: 16px; margin: 0; }}\n\
         .apr-header-line {{ font-size: 0.82rem; color: var(--green); font-weight: 700; margin: 0; overflow-wrap: anywhere; }}\n\
         .apr-sha-box {{ font-size: 0.78rem; background: var(--bg-elev); border: 1px solid var(--border-subtle); border-radius: 6px; padding: 8px 10px; }}\n\
         .apr-sha {{ color: var(--text-secondary); overflow-wrap: anywhere; word-break: break-all; }}\n\
         .apr-graph-list {{ margin: 0; padding-left: 20px; display: grid; gap: 6px; font-size: 0.8rem; color: var(--text-secondary); overflow-wrap: anywhere; }}\n\
         .tab-bar {{ display: flex; flex-wrap: wrap; gap: 6px; }}\n\
         .tab-pill {{ min-height: 44px; padding: 8px 12px; display: inline-flex; align-items: center; background: var(--bg-elev); border: 1px solid var(--border-subtle); border-radius: 6px; color: var(--text-secondary); font-size: 0.82rem; font-weight: 700; cursor: pointer; }}\n\
         .tab-panel {{ display: none; }}\n\
         #use-tab-cli:focus-visible ~ .tab-bar label[for=\"use-tab-cli\"], #use-tab-rust:focus-visible ~ .tab-bar label[for=\"use-tab-rust\"], #use-tab-py:focus-visible ~ .tab-bar label[for=\"use-tab-py\"] {{ outline: 2px solid var(--accent); outline-offset: 2px; }}\n\
         #use-tab-cli:checked ~ .tab-bar label[for=\"use-tab-cli\"], #use-tab-rust:checked ~ .tab-bar label[for=\"use-tab-rust\"], #use-tab-py:checked ~ .tab-bar label[for=\"use-tab-py\"] {{ border-color: var(--accent); background: var(--accent); color: var(--accent-ink); }}\n\
         #use-tab-cli:checked ~ .tab-panels .tab-panel-cli, #use-tab-rust:checked ~ .tab-panels .tab-panel-rust, #use-tab-py:checked ~ .tab-panels .tab-panel-py {{ display: block; }}\n\
         .cheatsheet-board {{ display: grid; grid-template-columns: repeat(auto-fit, minmax(min(100%, 440px), 1fr)); gap: 18px; margin: 20px 0 28px; }}\n\
         .sheet-panel {{ background: var(--bg-surface); border: 1px solid var(--border-subtle); border-radius: 8px; padding: 16px; display: flex; flex-direction: column; gap: 12px; min-width: 0; max-width: 100%; }}\n\
         .sheet-panel-head {{ display: flex; align-items: center; justify-content: space-between; gap: 10px; border-bottom: 1px solid var(--border-subtle); padding-bottom: 10px; min-width: 0; }}\n\
         .sheet-panel-head h2 {{ margin: 0; font-size: 1.05rem; color: var(--text-primary); overflow-wrap: anywhere; }}\n\
         .sheet-badge {{ flex-shrink: 0; padding: 2px 8px; border-radius: 4px; background: var(--bg-elev); border: 1px solid var(--accent); color: var(--accent); font-size: 0.72rem; font-weight: 700; letter-spacing: 0.06em; text-transform: uppercase; }}\n\
         .sheet-rows {{ margin: 0; display: grid; gap: 10px; min-width: 0; }}\n\
         .sheet-row {{ display: grid; grid-template-columns: minmax(0, 1fr); gap: 4px; padding-bottom: 10px; border-bottom: 1px solid var(--border-subtle); min-width: 0; }}\n\
         .sheet-row:last-child {{ border-bottom: none; padding-bottom: 0; }}\n\
         .sheet-cmd {{ margin: 0; min-width: 0; max-width: 100%; }}\n\
         .sheet-cmd code {{ display: inline-block; max-width: 100%; padding: 2px 6px; border-radius: 4px; background: var(--bg-elev); border: 1px solid var(--border-subtle); color: var(--green); font-size: 0.84rem; overflow-wrap: anywhere; word-break: break-word; }}\n\
         .sheet-desc {{ margin: 0; color: var(--text-secondary); font-size: 0.86rem; line-height: 1.45; overflow-wrap: anywhere; }}\n\
         .sheet-snippet {{ margin: 4px 0 0; font-size: 0.82rem; max-width: 100%; overflow-x: auto; }}\n\
         @media (prefers-reduced-motion: reduce) {{\n\
           *, *::before, *::after {{ animation-duration: 0.01ms !important; transition-duration: 0.01ms !important; scroll-behavior: auto !important; }}\n\
         }}\n\
         @media print {{\n\
           .site-header, details.share-menu, .actions, footer.share-brand {{ display: none; }}\n\
           body, html {{ background: var(--bg-ground); }}\n\
           .cheatsheet-board {{ grid-template-columns: repeat(2, minmax(0, 1fr)); gap: 12px; }}\n\
           .sheet-panel {{ break-inside: avoid; page-break-inside: avoid; }}\n\
           pre, .sheet-snippet {{ white-space: pre-wrap; overflow-wrap: anywhere; }}\n\
         }}\n\
         [data-embed-chrome=\"0\"], [data-embed-chrome=\"0\"] body {{ overflow: hidden; margin: 0; padding: 0; width: 100vw; height: 100vh; }}\n\
         [data-embed-chrome=\"0\"] .site-header, [data-embed-chrome=\"0\"] footer.share-brand, [data-embed-chrome=\"0\"] .sim-controls, [data-embed-chrome=\"0\"] .sim-export-bar, [data-embed-chrome=\"0\"] .sim-readouts, [data-embed-chrome=\"0\"] .touch-pad, [data-embed-chrome=\"0\"] .kbd-legend, [data-embed-chrome=\"0\"] details.share-menu, [data-embed-chrome=\"0\"] details.apr-editor, [data-embed-chrome=\"0\"] .actions, [data-embed-chrome=\"0\"] .breadcrumb, [data-embed-chrome=\"0\"] .eyebrow, [data-embed-chrome=\"0\"] h1, [data-embed-chrome=\"0\"] h2, [data-embed-chrome=\"0\"] .lede, [data-embed-chrome=\"0\"] .muted, [data-embed-chrome=\"0\"] .math-box, [data-embed-chrome=\"0\"] .proof-tree, [data-embed-chrome=\"0\"] .meta-grid, [data-embed-chrome=\"0\"] .notice, [data-embed-chrome=\"0\"] pre {{ display: none; }}\n\
         [data-embed-chrome=\"0\"] main, [data-embed-chrome=\"0\"] .wrap, [data-embed-chrome=\"0\"] .sim-stage-wrap, [data-embed-chrome=\"0\"] .game-stage-wrap, [data-embed-chrome=\"0\"] .sim-stage {{ max-width: none; max-height: none; width: 100vw; height: 100vh; margin: 0; padding: 0; border: none; border-radius: 0; }}\n\
         [data-embed-chrome=\"0\"] .sim-stage canvas {{ width: 100vw; height: 100vh; max-width: none; max-height: none; aspect-ratio: auto; }}\n\
         [data-embed-alpha=\"1\"], [data-embed-alpha=\"1\"] body, [data-embed-alpha=\"1\"] .sim-stage, [data-embed-alpha=\"1\"] .sim-stage canvas {{ background: transparent; }}\n",
        bg_ground = t.bg_ground,
        bg_surface = t.bg_surface,
        bg_elev = t.bg_elev,
        border_subtle = t.border_subtle,
        text_primary = t.text_primary,
        text_secondary = t.text_secondary,
        text_muted = t.text_muted,
        accent = t.accent,
        accent_ink = t.accent_ink,
        green = t.green,
        blue = t.blue,
        coral = t.coral,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::content::load;
    use std::path::Path;

    #[test]
    fn css_uses_all_tokens_and_dark_scheme() {
        let content_dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../content");
        let c = load(&content_dir).expect("loads");
        let css = render_css(&c.tokens);
        assert!(css.contains("color-scheme: dark;"));
        assert!(css.contains("min-height: 44px;"));
        assert!(css.contains(&c.tokens.bg_ground));
        assert!(css.contains(&c.tokens.accent));
        assert!(css.contains("[data-sim-root]:focus-visible"));
        assert!(css.contains(".kbd-legend"));
        assert!(!css.contains("\\\n"), "stray trailing backslash in CSS");
        assert!(css.contains("}\n.contract-table th, .contract-table td {"));
        assert!(css.contains(".touch-pad"));
        assert!(css.contains(".touch-pad button"));
        assert!(css.contains(".touch-pad button.touch-flag"));
        assert!(css.contains("min-width: 48px; min-height: 48px;"));
        assert!(css.contains("touch-action: none;"));
        assert!(css.contains("user-select: none;"));
        assert!(css.contains(".sim-stage-wrap:fullscreen"));
        assert!(css.contains(".sim-poster[hidden] { display: none; }"));
        assert!(css.contains(".sim-stage-wrap.is-fullscreen"));
        assert!(css.contains("details.apr-editor"));
        assert!(css.contains("textarea[data-apr-spec]"));
        assert!(css.contains("button[data-apr-fix]"));
        assert!(css.contains("input[data-apr-share-url]"));
        assert!(css.contains(".maps-layout"));
        assert!(css.contains("@media (max-width: 820px)"));
        assert!(css.contains(".model-hub-grid"));
        assert!(css.contains(".facet-bar"));
        assert!(css.contains(".estimator-diagram"));
        assert!(!css.contains('\\'));
        assert!(css.contains("\n.kbd-legend {"));
        assert!(css.contains(".cheatsheet-board"));
        assert!(css.contains(".sheet-panel"));
        assert!(css.contains("@media print"));
        assert!(css.contains("@media (prefers-reduced-motion: reduce)"));
        assert!(css.contains("canvas:focus-visible"));
        assert!(css.contains(".nb-pan { touch-action: pan-y; }"));
        assert!(css.contains(".nb-brush { touch-action: none; }"));
        assert!(css.contains(".nb-controls button { min-height: 44px; min-width: 44px; }"));
        assert!(css.contains("input[data-nb-share]"));
        assert!(css.contains(".table-scroll table { width: 100%; table-layout: fixed;"));
        assert!(css.contains(".sim-export-bar"));
        assert!(css.contains("details.mp4-burnins"));
        assert!(css.contains("[data-embed-chrome=\"0\"]"));
        assert!(css.contains("[data-embed-alpha=\"1\"]"));
    }
}
