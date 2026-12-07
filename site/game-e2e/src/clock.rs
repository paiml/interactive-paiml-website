//! Test-harness-only CDP virtual-clock init script, WebGL2 `preserveDrawingBuffer` hook,
//! and in-page `64x36` downsampled canvas probe.
//!
//! Injected solely via `Page.addScriptToEvaluateOnNewDocument` — never shipped in `site/public/`.

use serde::Deserialize;

/// Default virtual frame step (60 Hz).
pub const DEFAULT_DT_MS: f64 = 16.6667;

/// Maximum permitted virtual frame delta so unclamped `dt` crates never blow up.
pub const MAX_DT_MS: f64 = 33.3333;

/// In-page `64x36` downsampled canvas probe returned by `window.__studioClock.probeCanvas(...)`.
#[derive(Clone, Debug, Deserialize, PartialEq)]
pub struct CanvasProbe {
    pub ok: bool,
    pub width: f64,
    pub height: f64,
    pub backing_width: u32,
    pub backing_height: u32,
    pub distinct_colors: usize,
    pub non_bg_pixels: usize,
    pub frame_hash: String,
}

impl CanvasProbe {
    /// True iff the canvas has nonzero backing dimensions, visible size, and diverse pixels.
    #[must_use]
    pub fn is_non_blank(&self) -> bool {
        self.ok
            && self.backing_width > 0
            && self.backing_height > 0
            && self.width > 100.0
            && self.height > 50.0
            && self.distinct_colors >= 6
            && self.non_bg_pixels >= 25
    }

    /// True iff the canvas has nonzero backing dimensions and rendered non-background content
    /// (supports sparse/monochrome terminal canvases as well as full-color scenes).
    #[must_use]
    pub fn has_content(&self) -> bool {
        self.ok
            && self.backing_width > 0
            && self.backing_height > 0
            && self.width > 100.0
            && self.height > 50.0
            && self.distinct_colors >= 2
            && self.non_bg_pixels >= 1
    }
}

/// Test-harness-only init script injected via `Page.addScriptToEvaluateOnNewDocument`.
pub const VIRTUAL_CLOCK_INIT_JS: &str = r#"(() => {
  if (window.__studioClock) return;

  const epochOriginMs = 1700000000000;
  let nowMs = 1000.0;
  let prngState = 0x5EED0001 >>> 0;
  let nextRafId = 1;
  let rafQueue = new Map();
  const origRaf = window.requestAnimationFrame.bind(window);
  const origGetContext = HTMLCanvasElement.prototype.getContext;

  const nextU32 = () => {
    prngState = (prngState + 0x6D2B79F5) >>> 0;
    let t = Math.imul(prngState ^ (prngState >>> 15), 1 | prngState);
    t = (t + Math.imul(t ^ (t >>> 7), 61 | t)) ^ t;
    return ((t ^ (t >>> 14)) >>> 0);
  };

  Math.random = () => nextU32() / 4294967296;

  if (window.crypto && typeof window.crypto.getRandomValues === 'function') {
    window.crypto.getRandomValues = (arr) => {
      const bytes = new Uint8Array(arr.buffer, arr.byteOffset, arr.byteLength);
      for (let i = 0; i < bytes.length; i++) {
        bytes[i] = nextU32() & 0xFF;
      }
      return arr;
    };
  }

  performance.now = () => nowMs;
  Date.now = () => Math.floor(epochOriginMs + nowMs);

  window.requestAnimationFrame = (cb) => {
    const id = nextRafId++;
    rafQueue.set(id, cb);
    return id;
  };
  window.cancelAnimationFrame = (id) => {
    rafQueue.delete(id);
  };

  HTMLCanvasElement.prototype.getContext = function (kind, opts) {
    if (kind === 'webgl' || kind === 'webgl2' || kind === 'experimental-webgl') {
      const merged = Object.assign({}, opts || {}, { preserveDrawingBuffer: true });
      return origGetContext.call(this, kind, merged);
    }
    return origGetContext.apply(this, arguments);
  };

  const injectNoAnimCss = () => {
    if (document.getElementById('__studio-no-anim')) return;
    if (document.querySelector('meta[http-equiv="Content-Security-Policy"]')) return;
    const host = document.head || document.documentElement;
    if (!host) return;
    const style = document.createElement('style');
    style.id = '__studio-no-anim';
    style.textContent = '*,*::before,*::after{transition:none !important;animation:none !important;}';
    host.appendChild(style);
  };
  if (document.readyState === 'loading') {
    document.addEventListener('DOMContentLoaded', injectNoAnimCss, { once: true });
  } else {
    injectNoAnimCss();
  }

  let probeCanvasEl = null;
  let probeCtx = null;

  const ensureProbeCtx = () => {
    if (!probeCanvasEl) {
      probeCanvasEl = document.createElement('canvas');
      probeCanvasEl.width = 64;
      probeCanvasEl.height = 36;
      probeCtx = probeCanvasEl.getContext('2d', { willReadFrequently: true });
    }
    return probeCtx;
  };

  const hashBytes = async (u8) => {
    if (window.crypto && window.crypto.subtle) {
      const digest = await window.crypto.subtle.digest('SHA-256', u8);
      return Array.from(new Uint8Array(digest))
        .map((b) => b.toString(16).padStart(2, '0'))
        .join('');
    }
    let h1 = 0x811c9dc5;
    let h2 = 0x1000193;
    for (let i = 0; i < u8.length; i++) {
      h1 = Math.imul(h1 ^ u8[i], 0x01000193) >>> 0;
      h2 = Math.imul(h2 ^ (u8[i] + i), 0x85ebca6b) >>> 0;
    }
    return (h1.toString(16).padStart(8, '0') + h2.toString(16).padStart(8, '0')).repeat(4);
  };

  window.__studioClock = {
    now: () => nowMs,
    epochOriginMs,
    reseed: (seed) => {
      prngState = ((Number(seed) || 1) >>> 0) || 1;
      return prngState;
    },
    stepFrames: async (n, dtMs) => {
      const rawDt = Number(dtMs);
      const dt = Math.min(Math.max(Number.isFinite(rawDt) && rawDt > 0 ? rawDt : 16.6667, 0.001), 33.3333);
      const count = Math.max(0, Math.floor(Number(n) || 0));
      for (let i = 0; i < count; i++) {
        nowMs += dt;
        const batch = Array.from(rafQueue.values());
        rafQueue.clear();
        for (const cb of batch) {
          try {
            cb(nowMs);
          } catch (err) {
            console.error(err && err.message ? err.message : String(err));
          }
        }
        await Promise.resolve();
        await Promise.resolve();
      }
      return nowMs;
    },
    flushCompositorFrames: async (n) => {
      const count = Math.max(1, Math.floor(Number(n) || 1));
      for (let i = 0; i < count; i++) {
        await new Promise((resolve) => origRaf(() => resolve()));
      }
      return nowMs;
    },
    probeCanvas: async (selector) => {
      const c = document.querySelector(selector || 'canvas[data-sim-canvas]');
      if (!c) {
        return {
          ok: false, width: 0, height: 0, backing_width: 0, backing_height: 0,
          distinct_colors: 0, non_bg_pixels: 0, frame_hash: ''
        };
      }
      const rect = c.getBoundingClientRect();
      if (c.width === 0 || c.height === 0 || rect.width <= 0 || rect.height <= 0) {
        return {
          ok: false, width: rect.width, height: rect.height,
          backing_width: c.width, backing_height: c.height,
          distinct_colors: 0, non_bg_pixels: 0, frame_hash: ''
        };
      }
      const ctx = ensureProbeCtx();
      ctx.clearRect(0, 0, 64, 36);
      ctx.drawImage(c, 0, 0, 64, 36);
      const data = ctx.getImageData(0, 0, 64, 36).data;
      const bgR = data[0], bgG = data[1], bgB = data[2];
      const colors = new Set();
      let nonBg = 0;
      for (let i = 0; i < data.length; i += 4) {
        const r = data[i], g = data[i + 1], b = data[i + 2];
        colors.add((r << 16) | (g << 8) | b);
        if (Math.abs(r - bgR) + Math.abs(g - bgG) + Math.abs(b - bgB) > 8) {
          nonBg++;
        }
      }
      const frameHash = await hashBytes(new Uint8Array(data.buffer, data.byteOffset, data.byteLength));
      return {
        ok: true,
        width: rect.width,
        height: rect.height,
        backing_width: c.width,
        backing_height: c.height,
        distinct_colors: colors.size,
        non_bg_pixels: nonBg,
        frame_hash: frameHash
      };
    }
  };
})();"#;

/// Build JS expression to step the virtual clock by `frames` frames with clamped `dt_ms`.
#[must_use]
pub fn step_frames_js(frames: u32, dt_ms: f64) -> String {
    let clamped = dt_ms.clamp(0.001, MAX_DT_MS);
    format!("window.__studioClock.stepFrames({frames}, {clamped:.4})")
}

/// Build JS expression to await `frames` real compositor `rAF` frames.
#[must_use]
pub fn flush_compositor_js(frames: u32) -> String {
    format!("window.__studioClock.flushCompositorFrames({frames})")
}

/// Build JS expression to reseed the harness deterministic PRNG.
#[must_use]
pub fn reseed_js(seed: u64) -> String {
    let s = (seed as u32).max(1);
    format!("window.__studioClock.reseed({s})")
}

/// Build JS expression to run the in-page `64x36` downsampled canvas probe.
#[must_use]
pub fn probe_canvas_js(selector: &str) -> String {
    format!(
        "window.__studioClock.probeCanvas({})",
        serde_json::json!(selector)
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn generates_clamped_clock_expressions_and_evaluates_probe_validity() {
        assert!(VIRTUAL_CLOCK_INIT_JS.contains("__studioClock"));
        assert!(VIRTUAL_CLOCK_INIT_JS.contains("preserveDrawingBuffer: true"));
        assert!(VIRTUAL_CLOCK_INIT_JS.contains("transition:none !important"));
        assert!(VIRTUAL_CLOCK_INIT_JS.contains("getRandomValues"));

        assert_eq!(
            step_frames_js(6, 99.0),
            "window.__studioClock.stepFrames(6, 33.3333)"
        );
        assert_eq!(
            step_frames_js(4, DEFAULT_DT_MS),
            "window.__studioClock.stepFrames(4, 16.6667)"
        );
        assert_eq!(
            flush_compositor_js(2),
            "window.__studioClock.flushCompositorFrames(2)"
        );
        assert_eq!(reseed_js(0), "window.__studioClock.reseed(1)");
        assert_eq!(reseed_js(8001), "window.__studioClock.reseed(8001)");
        assert_eq!(
            probe_canvas_js("canvas[data-sim-canvas]"),
            "window.__studioClock.probeCanvas(\"canvas[data-sim-canvas]\")"
        );

        let good = CanvasProbe {
            ok: true,
            width: 320.0,
            height: 180.0,
            backing_width: 640,
            backing_height: 360,
            distinct_colors: 12,
            non_bg_pixels: 400,
            frame_hash: "a".repeat(64),
        };
        assert!(good.is_non_blank());
        assert!(good.has_content());

        let mut blank = good.clone();
        blank.distinct_colors = 1;
        assert!(!blank.is_non_blank());
        assert!(!blank.has_content());

        let mut zero_backing = good;
        zero_backing.backing_width = 0;
        assert!(!zero_backing.is_non_blank());
    }
}
