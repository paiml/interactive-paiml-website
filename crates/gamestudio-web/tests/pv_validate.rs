//! Host `pv validate` integration test verifying exported Game Studio Contract YAML.

use std::fs;
use std::process::Command;

use gamestudio_web::contracts::{evaluate_all, to_pv_contract_yaml};
use gamestudio_web::engine::Engine;
use gamestudio_web::spec::{GameSpec, TemplateId};

#[test]
fn exported_contract_yaml_passes_host_pv_validate() {
    let pv_check = Command::new("pv").arg("--version").output();
    let Ok(out) = pv_check else {
        // When `pv` CLI is absent in minimal CI images, strict structural checks in `--lib` apply;
        // if PV_STRICT=1 is set, fail loudly.
        assert!(
            std::env::var("PV_STRICT").is_err(),
            "PV_STRICT=1 set but `pv` binary is not on PATH"
        );
        return;
    };
    assert!(out.status.success(), "pv --version failed");

    let tmp = std::env::temp_dir().join(format!("gamestudio-pv-{}", std::process::id()));
    fs::create_dir_all(&tmp).expect("create temp dir");

    for tpl in [
        TemplateId::ElasticDuel,
        TemplateId::TorusHunter,
        TemplateId::PillarBoss3d,
        TemplateId::BlankSandbox,
    ] {
        let eng = Engine::new(GameSpec::from_template(tpl), false);
        let res = evaluate_all(&eng);
        let yaml = to_pv_contract_yaml(&eng.spec, &res);
        let path = tmp.join(format!("{}.yaml", tpl.as_str()));
        fs::write(&path, &yaml).expect("write yaml");

        let v = Command::new("pv")
            .arg("validate")
            .arg(&path)
            .output()
            .expect("run pv validate");
        let stdout = String::from_utf8_lossy(&v.stdout);
        let stderr = String::from_utf8_lossy(&v.stderr);
        assert!(
            v.status.success(),
            "pv validate failed for {}:\nstdout={stdout}\nstderr={stderr}\nYAML:\n{yaml}",
            tpl.as_str()
        );
        assert!(
            stdout.contains("0 error(s), 0 warning(s)"),
            "unexpected pv output for {}: {stdout}",
            tpl.as_str()
        );
    }

    let _ = fs::remove_dir_all(&tmp);
}
