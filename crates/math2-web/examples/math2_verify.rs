//! Local Rust executable invariant receipt verifier for Wave-2 `/math/` breakthroughs.

use math2_web::{
    computed_e8_density, e8_theta_shell_count, generate_e8_roots, magic_radial_witness,
    verify_e8_root_invariants, verify_full_tensor_4096, DiffusionSim, E8_DENSITY_EXACT,
};

fn main() {
    let roots = generate_e8_roots();
    assert!(
        verify_e8_root_invariants(&roots),
        "E8 root invariants failed"
    );
    let dens = computed_e8_density();
    assert!(
        (dens - E8_DENSITY_EXACT).abs() < 1e-14,
        "E8 density mismatch"
    );
    assert!(magic_radial_witness(2.0_f64.sqrt()).abs() < 1e-12);
    assert_eq!(e8_theta_shell_count(1), 240);
    println!(
        "e8-sphere-packing: PASS roots={} shells=8x30 density={:.12} == pi^4/384",
        roots.len(),
        dens
    );

    let tensor_err = verify_full_tensor_4096();
    assert_eq!(tensor_err, 0, "AlphaTensor 4096-entry verification failed");
    println!("alphatensor-4x4: PASS rank=47 F2 tensor_errors={tensor_err}/4096 (-26.6% vs 64)");

    let mut diff = DiffusionSim::new();
    for _ in 0..3 {
        assert!(diff.vp_max_err() < 1e-6, "VP SDE variance identity failed");
        assert!(
            diff.w2_action() <= diff.ode_action() + 1e-9,
            "Benamou-Brenier W2 OT action bound failed"
        );
        diff.cycle_scenario();
    }
    println!(
        "diffusion-sde-ot: PASS vp_err={:.2e} a_ot={:.6} <= a_ode={:.6}",
        diff.vp_max_err(),
        diff.w2_action(),
        diff.ode_action()
    );
}
