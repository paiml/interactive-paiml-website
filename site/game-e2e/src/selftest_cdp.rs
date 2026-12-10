//! Layer-2 `--self-test-cdp`: serves real defective HTML fixtures through `StaticServer`
//! to prove the live CDP observer kills console errors, 404 assets, frozen canvases,
//! swallowed `keydown` events, and games that do not replay, while passing a clean
//! positive-control fixture.

use crate::catalog::GameTarget;
use crate::cdp::{CdpDriver, ChromeProcess};
use crate::clock::VIRTUAL_CLOCK_INIT_JS;
use crate::ctx_err;
use crate::runner::{verify_game_changing, verify_game_with_driver, GameRunTelemetry};
use crate::server::StaticServer;
use std::fs;
use std::path::Path;
use std::time::Duration;

fn fixture_html(mode: &str) -> String {
    let extra_boot = match mode {
        "console-error" => "console.error('injected-cdp-defect');",
        "http-404" => "fetch('/missing-cdp-asset.wasm');",
        _ => "",
    };
    let frozen = if mode == "frozen-canvas" {
        "true"
    } else {
        "false"
    };
    let swallow_keys = if mode == "swallowed-keydown" {
        "true"
    } else {
        "false"
    };
    format!(
        r#"<!doctype html><html><head><meta charset="utf-8"><title>{mode}</title></head>
<body>
<div data-sim-poster style="display:none">poster</div>
<canvas data-sim-canvas data-games-mounted="1" width="320" height="180" style="width:320px;height:180px;display:block"></canvas>
<span data-sim-steps>0</span>
<span data-sim-invariant>fixture-v1 OK</span>
<span data-sim-metric>SCORE 0</span>
<button data-sim-scenario>Mode: AI (Switch)</button>
<button data-sim-toggle>Pause</button>
<button data-sim-reset>Reset</button>
<script>
(() => {{
  const c = document.querySelector('canvas[data-sim-canvas]');
  const ctx = c.getContext('2d');
  const stepsEl = document.querySelector('[data-sim-steps]');
  const scenBtn = document.querySelector('button[data-sim-scenario]');
  const togBtn = document.querySelector('[data-sim-toggle]');
  const rstBtn = document.querySelector('[data-sim-reset]');
  let steps = 0, paused = false, human = false, tick = 0;
  const frozen = {frozen};
  const swallowKeys = {swallow_keys};
  {extra_boot}
  const updateMode = () => {{ scenBtn.textContent = human ? 'Mode: Human (Switch)' : 'Mode: AI (Switch)'; }};
  scenBtn.addEventListener('click', () => {{ human = !human; updateMode(); }});
  togBtn.addEventListener('click', () => {{ paused = !paused; }});
  rstBtn.addEventListener('click', () => {{ steps = 0; tick = 0; stepsEl.textContent = '0'; draw(0); }});
  window.addEventListener('keydown', () => {{ if (!swallowKeys) {{ human = true; updateMode(); tick += 7; }} }});
  const draw = (t) => {{
    ctx.fillStyle = '#111827';
    ctx.fillRect(0, 0, c.width, c.height);
    const offset = frozen ? 0 : (t % 200);
    for (let i = 0; i < 8; i++) {{
      ctx.fillStyle = `rgb(${{30 + i * 28}}, ${{60 + i * 20}}, ${{90 + i * 18}})`;
      ctx.fillRect((offset + i * 24) % 280, 20 + i * 16, 36, 18);
    }}
  }};
  const loop = () => {{
    if (!paused) {{
      steps += 1;
      tick += 1;
      stepsEl.textContent = String(steps);
      draw(tick);
    }}
    requestAnimationFrame(loop);
  }};
  draw(0);
  requestAnimationFrame(loop);
}})();
</script></body></html>"#
    )
}

fn fixture_target(slug: &str) -> GameTarget {
    GameTarget {
        slug: slug.to_string(),
        game_id: format!("CDP-FIXTURE-{slug}"),
        title: slug.to_string(),
        bundle: "cdp-fixture".to_string(),
        preset: slug.to_string(),
        seed: 9001,
        route: format!("/fixtures/{slug}/"),
        is_studio: false,
    }
}

fn write_cdp_fixtures(root: &Path) -> Result<(), String> {
    for slug in [
        "positive-control",
        "console-error",
        "http-404",
        "frozen-canvas",
        "swallowed-keydown",
        "nondeterministic",
    ] {
        let dir = root.join("fixtures").join(slug);
        ctx_err(&dir.display().to_string(), fs::create_dir_all(&dir))?;
        let html_path = dir.join("index.html");
        ctx_err("write fixture", fs::write(html_path, fixture_html(slug)))?;
    }
    Ok(())
}

/// Make the page `slug` show another score the next time it is loaded, if it is the fixture
/// that must not replay.
fn change_before_replay(root: &Path, slug: &str) -> Result<(), String> {
    if slug != "nondeterministic" {
        return Ok(());
    }
    let path = root.join("fixtures").join(slug).join("index.html");
    let html = fixture_html(slug).replace("SCORE 0", "SCORE 1");
    ctx_err("change fixture", fs::write(path, html))
}

/// How a defective fixture must be caught.
enum Kill {
    /// Boot aborts on an error that names the fault the fixture plants.
    BootError(&'static str),
    /// The run completes and fails exactly these checks, and no others.
    Checks(&'static [&'static str]),
}

/// Each defective fixture and how it must be caught. A driver error or an unrelated failure
/// is never a kill.
const MUTANTS: &[(&str, Kill)] = &[
    ("console-error", Kill::BootError("injected-cdp-defect")),
    ("http-404", Kill::BootError("missing-cdp-asset")),
    (
        "frozen-canvas",
        Kill::Checks(&["canvas_animated", "deterministic_replay"]),
    ),
    (
        "swallowed-keydown",
        Kill::Checks(&[
            "input_responded",
            "key_action_responded",
            "differential_input_ok",
        ]),
    ),
    ("nondeterministic", Kill::Checks(&["deterministic_replay"])),
];

/// Accept `outcome` only if it shows the fixture `slug` was caught for its own defect.
fn check_killed(
    slug: &str,
    kill: &Kill,
    outcome: Result<GameRunTelemetry, String>,
) -> Result<(), String> {
    match (kill, outcome) {
        (Kill::BootError(marker), Err(e)) if e.contains("boot failed") && e.contains(marker) => {
            Ok(())
        }
        (Kill::BootError(_), Err(e)) => {
            Err(format!("cdp self-test mutant '{slug}' was not tested: {e}"))
        }
        (Kill::BootError(_), Ok(t)) => Err(format!(
            "cdp self-test mutant '{slug}' booted and failed {:?}, not at boot",
            t.failed_checks()
        )),
        (Kill::Checks(_), Err(e)) => {
            Err(format!("cdp self-test mutant '{slug}' was not tested: {e}"))
        }
        (Kill::Checks(must_fail), Ok(t)) => {
            let failed = t.failed_checks();
            if failed.is_empty() {
                return Err(format!(
                    "cdp self-test mutant '{slug}' unexpectedly passed live detection"
                ));
            }
            if failed.as_slice() == *must_fail {
                return Ok(());
            }
            Err(format!(
                "cdp self-test mutant '{slug}' failed {failed:?}, but must fail exactly {must_fail:?}"
            ))
        }
    }
}

/// Run the 6 real-HTML CDP self-test fixtures, written under `root` and served by `server`,
/// against any `CdpDriver`.
pub fn run_self_test_cdp_with_driver(
    driver: &mut dyn CdpDriver,
    server: &StaticServer,
    root: &Path,
) -> Result<Vec<String>, String> {
    driver.add_init_script(VIRTUAL_CLOCK_INIT_JS)?;
    let pos = verify_game_with_driver(driver, server, &fixture_target("positive-control"))?;
    if !pos.all_passed() {
        return Err(format!("cdp positive-control unexpectedly failed: {pos:?}"));
    }
    let mut log = vec!["cdp-positive-control: PASS".to_string()];

    for &(slug, ref kill) in MUTANTS {
        let outcome = verify_game_changing(driver, server, &fixture_target(slug), &mut || {
            change_before_replay(root, slug)
        });
        check_killed(slug, kill, outcome)?;
        log.push(format!("cdp-mutant-killed: {slug}"));
    }
    Ok(log)
}

/// Launch headless Chrome + `StaticServer` and prove real defective HTML fixtures are killed.
pub fn run_self_test_cdp(chrome_bin: &str) -> Result<Vec<String>, String> {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos());
    let root = std::env::temp_dir().join(format!(
        "ipaiml-cdp-selftest-{}-{nanos}",
        std::process::id()
    ));
    write_cdp_fixtures(&root)?;
    let server = StaticServer::start(root.clone())?;
    let chrome = ChromeProcess::launch(chrome_bin, Duration::from_secs(15))?;
    let mut client = chrome.connect_page()?;
    let res = run_self_test_cdp_with_driver(&mut client, &server, &root);
    drop(client);
    drop(chrome);
    drop(server);
    let _ = fs::remove_dir_all(&root);
    res
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::cell::Cell;
    use std::path::PathBuf;

    struct FixtureMockDriver {
        root: PathBuf,
        route: String,
        metric: String,
        refuse_changed: bool,
        steps: u64,
        paused: bool,
        human: bool,
        frame: Cell<u8>,
        pass_mutants: bool,
        fail_positive: bool,
    }

    impl FixtureMockDriver {
        fn new(root: &Path) -> Self {
            Self {
                root: root.to_path_buf(),
                route: String::new(),
                metric: String::new(),
                refuse_changed: false,
                steps: 0,
                paused: false,
                human: false,
                frame: Cell::new(1),
                pass_mutants: false,
                fail_positive: false,
            }
        }

        fn probe_json(&self) -> serde_json::Value {
            let is_frozen = self.route.contains("frozen-canvas") && !self.pass_mutants;
            let v = if is_frozen { 0 } else { self.frame.get() };
            self.frame.set(self.frame.get().wrapping_add(1));
            json!({
                "ok": true, "width": 320.0, "height": 180.0,
                "backing_width": 320, "backing_height": 180,
                "distinct_colors": 8, "non_bg_pixels": 400,
                "frame_hash": format!("{v:02x}").repeat(32)
            })
        }

        fn snapshot_json(&self) -> serde_json::Value {
            let inv = if self.fail_positive && self.route.contains("positive-control") {
                "FAIL"
            } else {
                "fixture-v1 OK"
            };
            let scen = if self.human {
                "Mode: Human (Switch)"
            } else {
                "Mode: AI (Switch)"
            };
            json!({
                "steps": self.steps, "poster_hidden": true, "canvas_visible": true,
                "wasm_mounted": true, "scenario_text": scen, "invariant_text": inv,
                "metric_text": self.metric, "canvas_clip": {"w":320.0,"h":180.0},
                "canvas_center": {"x":160.0,"y":90.0}, "scenario_btn": {"x":10.0,"y":10.0},
                "toggle_btn": {"x":20.0,"y":10.0}, "reset_btn": {"x":30.0,"y":10.0}
            })
        }
    }

    impl CdpDriver for FixtureMockDriver {
        fn navigate(&mut self, url: &str) -> Result<(), String> {
            self.route = url.to_string();
            self.steps = 0;
            self.paused = false;
            self.human = false;
            self.frame.set(1);
            let (_, slug) = url.split_once("/fixtures/").unwrap();
            let page = self.root.join("fixtures").join(slug).join("index.html");
            let html = fs::read_to_string(page).unwrap();
            let (_, metric) = html.split_once("<span data-sim-metric>").unwrap();
            self.metric = metric.split_once('<').unwrap().0.to_string();
            if self.refuse_changed && self.metric != "SCORE 0" {
                return Err("page did not load".into());
            }
            Ok(())
        }
        fn eval_json(&mut self, expr: &str) -> Result<serde_json::Value, String> {
            if expr.contains("scrollIntoView") || expr.contains("__studioClock.reseed") {
                return Ok(json!(true));
            }
            if expr.contains("__studioClock.stepFrames")
                || expr.contains("__studioClock.flushCompositorFrames")
            {
                self.steps += u64::from(!self.paused) * 4;
                return Ok(json!(1016.6667));
            }
            if expr.contains("__studioClock.probeCanvas") {
                return Ok(self.probe_json());
            }
            Ok(self.snapshot_json())
        }
        fn click(&mut self, x: f64, _y: f64) -> Result<(), String> {
            if (x - 10.0).abs() < 1.0 {
                self.human = !self.human;
            } else if (x - 20.0).abs() < 1.0 {
                self.paused = !self.paused;
            } else if (x - 30.0).abs() < 1.0 {
                self.steps = 0;
            }
            Ok(())
        }
        fn key_event(&mut self, _k: &str, _key: &str, _c: &str, _vk: i64) -> Result<(), String> {
            if !self.route.contains("swallowed-keydown") || self.pass_mutants {
                self.human = true;
            }
            Ok(())
        }
        fn capture_clip_png(
            &mut self,
            _x: f64,
            _y: f64,
            _w: f64,
            _h: f64,
        ) -> Result<Vec<u8>, String> {
            Ok(Vec::new())
        }
        fn add_init_script(&mut self, _s: &str) -> Result<(), String> {
            Ok(())
        }
        fn set_emulated_media(&mut self, _m: &str) -> Result<(), String> {
            Ok(())
        }
        fn set_viewport(&mut self, _w: u32, _h: u32, _d: f64) -> Result<(), String> {
            Ok(())
        }
        fn grant_clipboard_permission(&mut self, _origin: &str) -> Result<(), String> {
            Ok(())
        }
        fn set_download_dir(&mut self, _dir: &std::path::Path) -> Result<(), String> {
            Ok(())
        }
        fn take_console_errors(&mut self) -> Vec<String> {
            if self.route.contains("console-error") && !self.pass_mutants {
                vec!["console.error: injected-cdp-defect".into()]
            } else {
                Vec::new()
            }
        }
        fn take_network_errors(&mut self) -> Vec<String> {
            if self.route.contains("http-404") && !self.pass_mutants {
                vec!["http.404: /missing-cdp-asset.wasm".into()]
            } else {
                Vec::new()
            }
        }
    }

    #[test]
    fn cdp_self_test_kills_all_five_defective_fixtures_and_rejects_bad_configs() {
        let dir = std::env::temp_dir().join(format!("ipaiml-cdp-st-unit-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        write_cdp_fixtures(&dir).unwrap();
        let srv = StaticServer::start(dir.clone()).unwrap();

        let mut ok_drv = FixtureMockDriver::new(&dir);
        assert!(ok_drv
            .grant_clipboard_permission("http://127.0.0.1")
            .is_ok());
        assert!(ok_drv.set_download_dir(&dir).is_ok());
        let log = run_self_test_cdp_with_driver(&mut ok_drv, &srv, &dir).expect("cdp self-test");
        assert_eq!(log.len(), 6);
        let page = |slug: &str| {
            fs::read_to_string(dir.join("fixtures").join(slug).join("index.html")).unwrap()
        };
        assert!(page("nondeterministic").contains("SCORE 1"));
        assert!(page("frozen-canvas").contains("SCORE 0"));
        assert!(ok_drv
            .capture_clip_png(0.0, 0.0, 1.0, 1.0)
            .unwrap()
            .is_empty());

        let mut bad_pos = FixtureMockDriver::new(&dir);
        bad_pos.fail_positive = true;
        assert!(run_self_test_cdp_with_driver(&mut bad_pos, &srv, &dir).is_err());

        let mut leaky = FixtureMockDriver::new(&dir);
        leaky.pass_mutants = true;
        assert!(run_self_test_cdp_with_driver(&mut leaky, &srv, &dir).is_err());
        assert!(run_self_test_cdp("/nonexistent-chrome-bin").is_err());

        drop(srv);
        let _ = fs::remove_dir_all(&dir);
    }

    /// Run the self-test on fresh pages, rewriting the copy of them in `changed` under the
    /// same directory, with a driver that may refuse to load a rewritten page.
    fn self_test_error(name: &str, changed: &str, refuse_changed: bool) -> String {
        let dir = std::env::temp_dir().join(format!("ipaiml-cdp-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        write_cdp_fixtures(&dir).unwrap();
        let srv = StaticServer::start(dir.clone()).unwrap();
        let mut driver = FixtureMockDriver::new(&dir);
        driver.refuse_changed = refuse_changed;
        let result = run_self_test_cdp_with_driver(&mut driver, &srv, &dir.join(changed));
        drop(srv);
        let _ = fs::remove_dir_all(&dir);
        result.expect_err("the self-test must fail")
    }

    #[test]
    fn an_error_is_not_a_killed_nondeterministic_mutant() {
        let load = self_test_error("load", "", true);
        let said = "mutant 'nondeterministic' was not tested: page did not load";
        assert!(load.contains(said), "{load}");
        let write = self_test_error("write", "absent", false);
        let said = "mutant 'nondeterministic' was not tested: change fixture";
        assert!(write.contains(said), "{write}");
    }

    #[test]
    fn a_driver_error_is_not_a_kill_for_any_mutant() {
        for &(slug, ref kill) in MUTANTS {
            let err = check_killed(slug, kill, Err("chrome crashed".into())).unwrap_err();
            assert!(err.contains("was not tested: chrome crashed"), "{err}");
        }
    }

    #[test]
    fn a_boot_error_without_the_planted_fault_is_not_a_kill() {
        let kill = Kill::BootError("injected-cdp-defect");
        let other = "/fixtures/console-error/: boot failed with console_errs=[], http_errs=[\"x\"]";
        let err = check_killed("console-error", &kill, Err(other.into())).unwrap_err();
        assert!(err.contains("was not tested"), "{err}");
        let timeout =
            "/fixtures/console-error/: timed out (console_errs=[\"injected-cdp-defect\"])";
        let err = check_killed("console-error", &kill, Err(timeout.into())).unwrap_err();
        assert!(err.contains("was not tested"), "{err}");
    }

    #[test]
    fn a_checks_mutant_that_passes_every_check_is_not_killed() {
        let dir = std::env::temp_dir().join(format!("ipaiml-cdp-pass-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        write_cdp_fixtures(&dir).unwrap();
        let srv = StaticServer::start(dir.clone()).unwrap();
        let mut driver = FixtureMockDriver::new(&dir);
        driver.pass_mutants = true;
        let run = verify_game_changing(
            &mut driver,
            &srv,
            &fixture_target("frozen-canvas"),
            &mut || Ok(()),
        );
        let kill = Kill::Checks(&["canvas_animated", "deterministic_replay"]);
        let err = check_killed("frozen-canvas", &kill, run).unwrap_err();
        assert!(err.contains("unexpectedly passed live detection"), "{err}");
        drop(srv);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_mutant_that_fails_another_check_is_not_killed() {
        let dir = std::env::temp_dir().join(format!("ipaiml-cdp-other-{}", std::process::id()));
        write_cdp_fixtures(&dir).unwrap();
        let srv = StaticServer::start(dir.clone()).unwrap();
        let mut driver = FixtureMockDriver::new(&dir);
        let run = verify_game_with_driver(&mut driver, &srv, &fixture_target("frozen-canvas"));
        let kill = Kill::Checks(&["deterministic_replay"]);
        let err = check_killed("nondeterministic", &kill, run).unwrap_err();
        assert!(err.contains("canvas_animated"), "{err}");
        drop(srv);
        let _ = fs::remove_dir_all(&dir);
    }
}
