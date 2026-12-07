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
         .skip-link {{ position: absolute; left: -9999px; top: 0; padding: 12px 16px; background: var(--accent); color: var(--accent-ink); font-weight: 700; }}\n\
         .skip-link:focus {{ left: 16px; top: 16px; z-index: 100; }}\n\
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
         .sim-stage-wrap:focus-visible, [data-sim-root]:focus-visible, .sim-controls button:focus-visible, .sim-controls select:focus-visible {{ outline: 2px solid var(--accent); outline-offset: 2px; }}\n\
         .sim-stage canvas {{ width: 100%; aspect-ratio: 16 / 9; background: var(--bg-ground); }}\n\
         .sim-poster {{ position: absolute; inset: 0; display: flex; align-items: center; justify-content: center; background: var(--bg-ground); }}\n\
         .sim-controls {{ display: flex; flex-wrap: wrap; align-items: center; gap: 10px; margin: 14px 0; }}\n\
         .sim-controls button, .sim-controls select {{ min-height: 44px; padding: 8px 14px; background: var(--bg-elev); color: var(--text-primary); border: 1px solid var(--border-subtle); border-radius: 6px; font-family: inherit; font-size: 0.88rem; cursor: pointer; }}\n\
         .sim-controls label {{ color: var(--text-muted); font-size: 0.85rem; }}\n\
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
         @media (max-width: 900px) {{ .studio-grid {{ grid-template-columns: 1fr; }} }}\n\
         .studio-pane {{ background: var(--bg-surface); border: 1px solid var(--border-subtle); border-radius: 8px; padding: 16px; display: grid; gap: 14px; }}\n\
         .studio-field {{ display: grid; gap: 4px; font-size: 0.85rem; }}\n\
         .studio-field label {{ color: var(--text-secondary); font-weight: 700; display: flex; justify-content: space-between; }}\n\
         .studio-field select, .studio-field button {{ min-height: 44px; padding: 8px 12px; background: var(--bg-elev); color: var(--text-primary); border: 1px solid var(--border-subtle); border-radius: 6px; font-family: inherit; font-size: 0.86rem; cursor: pointer; }}\n\
         .studio-field select:focus-visible, .studio-field button:focus-visible, .studio-slider:focus-visible {{ outline: 2px solid var(--accent); outline-offset: 2px; }}\n\
         .studio-slider {{ width: 100%; min-height: 44px; accent-color: var(--accent); cursor: pointer; margin: 0; }}\n\
         .studio-workbench {{ display: grid; gap: 10px; border-top: 1px solid var(--border-subtle); padding-top: 12px; }}\n\
         .studio-btn-row {{ display: flex; flex-wrap: wrap; gap: 8px; }}\n\
         .studio-btn-row button {{ min-height: 44px; padding: 8px 12px; background: var(--bg-elev); color: var(--text-primary); border: 1px solid var(--border-subtle); border-radius: 6px; font-family: inherit; font-size: 0.84rem; cursor: pointer; }}\n\
         .studio-btn-row button[aria-pressed=\"true\"] {{ border-color: var(--accent); color: var(--accent); font-weight: 700; }}\n\
         .studio-btn-row button:disabled {{ opacity: 0.45; cursor: not-allowed; }}\n\
         .contract-table {{ width: 100%; border-collapse: collapse; margin: 12px 0; font-size: 0.84rem; }}\n\
         .contract-table th, .contract-table td {{ padding: 8px 10px; border-bottom: 1px solid var(--border-subtle); text-align: left; vertical-align: middle; }}\n\
         .contract-table th {{ color: var(--accent); font-size: 0.78rem; text-transform: uppercase; }}\n\
         .contract-table button {{ min-height: 44px; min-width: 88px; padding: 6px 10px; background: var(--bg-elev); color: var(--text-primary); border: 1px solid var(--border-subtle); border-radius: 6px; font-family: inherit; cursor: pointer; }}\n\
         .contract-table button[aria-pressed=\"true\"] {{ border-color: var(--coral); color: var(--coral); }}\n\
         .contract-table button:disabled {{ opacity: 0.4; cursor: not-allowed; }}\n\
         details.apr-editor {{ background: var(--bg-surface); border: 1px solid var(--border-subtle); border-radius: 8px; padding: 12px 16px; margin: 16px 0; }}\n\
         details.apr-editor > summary {{ min-height: 44px; display: flex; align-items: center; cursor: pointer; font-weight: 700; color: var(--accent); list-style: none; }}\n\
         details.apr-editor[open] > summary {{ margin-bottom: 12px; border-bottom: 1px solid var(--border-subtle); padding-bottom: 10px; }}\n\
         .apr-editor-body {{ display: grid; gap: 10px; }}\n\
         .apr-editor-body label {{ color: var(--text-secondary); font-size: 0.85rem; font-weight: 700; }}\n\
         textarea[data-apr-spec] {{ width: 100%; min-height: 140px; background: var(--bg-elev); color: var(--text-primary); border: 1px solid var(--border-subtle); border-radius: 6px; padding: 12px; font-family: inherit; font-size: 0.86rem; }}\n\
         .apr-editor-actions {{ display: flex; flex-wrap: wrap; gap: 10px; align-items: center; }}\n\
         button[data-apr-fix] {{ min-height: 44px; min-width: 44px; padding: 10px 16px; background: var(--accent); color: var(--accent-ink); border: 1px solid var(--accent); border-radius: 6px; font-family: inherit; font-size: 0.88rem; font-weight: 700; cursor: pointer; }}\n\
         input[data-apr-share-url] {{ width: 100%; min-height: 44px; padding: 8px 12px; background: var(--bg-elev); color: var(--text-secondary); border: 1px solid var(--border-subtle); border-radius: 6px; font-family: inherit; font-size: 0.84rem; }}\n\
         details.apr-editor > summary:focus-visible, textarea[data-apr-spec]:focus-visible, button[data-apr-fix]:focus-visible, input[data-apr-share-url]:focus-visible {{ outline: 2px solid var(--accent); outline-offset: 2px; }}\n\
         .touch-pad {{ display: flex; flex-wrap: wrap; align-items: center; justify-content: space-between; gap: 14px; margin: 12px 0; }}\n\
         .touch-dpad {{ display: grid; grid-template-columns: repeat(3, 56px); grid-template-rows: repeat(2, 56px); gap: 8px; }}\n\
         .touch-up {{ grid-column: 2; grid-row: 1; }}\n\
         .touch-left {{ grid-column: 1; grid-row: 2; }}\n\
         .touch-down {{ grid-column: 2; grid-row: 2; }}\n\
         .touch-right {{ grid-column: 3; grid-row: 2; }}\n\
         .touch-actions {{ display: flex; flex-wrap: wrap; gap: 10px; align-items: center; }}\n\
         .touch-pad button {{ min-width: 48px; min-height: 48px; padding: 8px 12px; background: var(--bg-elev); color: var(--text-primary); border: 1px solid var(--border-subtle); border-radius: 8px; font-family: inherit; font-size: 0.92rem; font-weight: 700; cursor: pointer; touch-action: none; user-select: none; -webkit-user-select: none; -webkit-touch-callout: none; }}\n\
         .touch-pad button.touch-fire {{ min-width: 68px; border-color: var(--accent); color: var(--accent); }}\n\
         .touch-pad button.touch-flag {{ min-width: 64px; border-color: var(--blue); color: var(--blue); }}\n\
         .touch-pad button.is-active, .touch-pad button:active {{ background: var(--accent); color: var(--accent-ink); border-color: var(--accent); }}\n\
         .touch-pad button:focus-visible {{ outline: 2px solid var(--accent); outline-offset: 2px; }}\n\
         .sim-stage-wrap:fullscreen, .sim-stage-wrap.is-fullscreen {{ position: fixed; inset: 0; z-index: 9999; width: 100%; height: 100%; margin: 0; padding: 12px; background: var(--bg-ground); display: flex; flex-direction: column; justify-content: space-between; overflow: hidden; border-radius: 0; }}\n\
         .sim-stage-wrap:fullscreen .sim-stage, .sim-stage-wrap.is-fullscreen .sim-stage {{ flex: 1 1 auto; min-height: 0; margin: 0 0 10px; display: flex; align-items: center; justify-content: center; }}\n\
         .sim-stage-wrap:fullscreen .sim-stage canvas, .sim-stage-wrap.is-fullscreen .sim-stage canvas {{ width: 100%; height: 100%; max-height: 100%; object-fit: contain; }}\n\
         .sim-stage-wrap:fullscreen .sim-controls, .sim-stage-wrap.is-fullscreen .sim-controls {{ margin: 6px 0; }}\n\
         .sim-stage-wrap:fullscreen .touch-pad, .sim-stage-wrap.is-fullscreen .touch-pad {{ margin: 6px 0; }}\n\
         .sim-stage-wrap:fullscreen .kbd-legend, .sim-stage-wrap.is-fullscreen .kbd-legend, .sim-stage-wrap:fullscreen details.apr-editor, .sim-stage-wrap.is-fullscreen details.apr-editor {{ display: none; }}\n",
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
        assert!(css.contains("details.apr-editor"));
        assert!(css.contains("textarea[data-apr-spec]"));
        assert!(css.contains("button[data-apr-fix]"));
        assert!(css.contains("input[data-apr-share-url]"));
        assert!(css.contains(".touch-pad button"));
        assert!(css.contains(".touch-pad button.touch-flag"));
        assert!(css.contains("min-width: 48px; min-height: 48px;"));
        assert!(css.contains("touch-action: none;"));
        assert!(css.contains(".sim-stage-wrap:fullscreen"));
        assert!(css.contains(".sim-stage-wrap.is-fullscreen"));
    }
}
