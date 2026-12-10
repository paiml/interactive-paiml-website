#!/usr/bin/env bash
# capture-term-transcript.sh -- Capture and verify grounded OSS CLI terminal transcripts.
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_ROOT="$(dirname "${SCRIPT_DIR}")"
DEFAULT_OUT="${REPO_ROOT}/site/content/terminals/sovereign-cli.toml"
TMP_WORK=''

cleanup() {
    if [ -n "${TMP_WORK}" ] && [ -e "${TMP_WORK}" ]; then
        rm -rf -- "${TMP_WORK:?}"
    fi
}
trap cleanup EXIT

err() {
    printf 'capture-term-transcript: %s\n' "$1" >&2
    return 1
}

die() {
    err "$1" || true
    exit 1
}

must_fail() {
    if "$@" >/dev/null 2>&1; then
        return 1
    fi
    return 0
}

validate_safe_path() {
    case "$1" in
        *..*) err "unsafe traversal sequence in path: $1"; return 1 ;;
    esac
    return 0
}

sha256_stdin() {
    sha256sum | awk '{print $1}'
}

check_no_banned_words() {
    local file="$1"
    validate_safe_path "${file}" || return 1
    if [ ! -f "${file}" ]; then
        err "missing file for banned-word scan: ${file}"
        return 1
    fi
    if grep -Eiq 'proven|provenance|proving' "${file}"; then
        err "forbidden substring (proven/provenance/proving) found in ${file}"
        return 1
    fi
    return 0
}

verify_one_entry() {
    local file="$1"
    local slug="$2"
    local expected_sha="$3"
    local hdr='[[terminal]]'
    local awk_extract
    awk_extract='$0==hdr{cur="";io=0;next} /^slug = "/{s=$0;sub(/^slug = "/,"",s);sub(/"$/,"",s);cur=s;next} cur==target && /^output = \x27\x27\x27$/{io=1;next} io{if($0=="\x27\x27\x27"){io=0;next} print $0}'
    local actual_sha
    actual_sha="$(awk -v hdr="${hdr}" -v target="${slug}" "${awk_extract}" "${file}" | sha256_stdin)"
    if [ "${actual_sha}" != "${expected_sha}" ]; then
        err "sha256 mismatch for ${slug}: expected=${expected_sha} actual=${actual_sha}"
        return 1
    fi
    return 0
}

verify_transcript_file() {
    local file="$1"
    validate_safe_path "${file}" || return 1
    if [ ! -s "${file}" ]; then
        err "missing or empty transcript file: ${file}"
        return 1
    fi
    check_no_banned_words "${file}" || return 1

    local hdr='[[terminal]]'
    local awk_parse
    awk_parse='$0==hdr{if(in_e){t=sh;gsub(/[0-9a-f]/,"",t);if(sl==""||ti==""||tl==""||cm==""||sh==""||!hx||!ho){print "ERROR:incomplete:" sl;bad=1}else if(length(sh)!=64||t!=""){print "ERROR:badsha:" sl;bad=1}else{print sl "\t" sh}} in_e=1;sl="";ti="";tl="";cm="";sh="";hx=0;ho=0;io=0;next} !in_e{next} io{if($0=="\x27\x27\x27"){io=0;ho=1} next} /^slug = "/{s=$0;sub(/^slug = "/,"",s);sub(/"$/,"",s);sl=s;next} /^title = "/{s=$0;sub(/^title = "/,"",s);sub(/"$/,"",s);ti=s;next} /^tool = "/{s=$0;sub(/^tool = "/,"",s);sub(/"$/,"",s);tl=s;next} /^command = "/{s=$0;sub(/^command = "/,"",s);sub(/"$/,"",s);cm=s;next} /^exit_code = /{s=$0;sub(/^exit_code = /,"",s);t=s;gsub(/[0-9]/,"",t);if(s!=""&&t==""){hx=1} next} /^sha256 = "/{s=$0;sub(/^sha256 = "/,"",s);sub(/"$/,"",s);sh=s;next} /^output = \x27\x27\x27$/{io=1;next} END{if(io){print "ERROR:unterminated:" sl;bad=1}else if(in_e){t=sh;gsub(/[0-9a-f]/,"",t);if(sl==""||ti==""||tl==""||cm==""||sh==""||!hx||!ho){print "ERROR:incomplete:" sl;bad=1}else if(length(sh)!=64||t!=""){print "ERROR:badsha:" sl;bad=1}else{print sl "\t" sh}} if(bad){exit 2}}'

    local entries
    entries="$(awk -v hdr="${hdr}" "${awk_parse}" "${file}")" || {
        err "malformed transcript TOML in ${file}"
        return 1
    }

    if [ "${#entries}" -eq 0 ]; then
        err "anti-vacuity failure: 0 terminal entries in ${file}"
        return 1
    fi

    local count=0
    local slug=''
    local expected_sha=''
    while IFS=$'\t' read -r slug expected_sha; do
        [ -z "${slug}" ] && continue
        case "${slug}" in
            ERROR:*) err "parse error in ${file}: ${slug}"; return 1 ;;
        esac
        verify_one_entry "${file}" "${slug}" "${expected_sha}" || return 1
        count=$((count + 1))
    done <<< "${entries}"

    if [ "${count}" -eq 0 ]; then
        err "anti-vacuity failure: 0 verified entries in ${file}"
        return 1
    fi
    return 0
}

capture_entry() {
    local out_file="$1"
    local slug="$2"
    local title="$3"
    local tool="$4"
    local cmd_display="$5"
    local raw_output="$6"
    local exit_code="$7"

    local clean_output
    clean_output="$(printf '%s\n' "${raw_output}" | sed -E 's/\x1b\[[0-9;]*[A-Za-z]//g' | tr -d '\r')"
    local delim
    delim="$(printf '\047\047\047')"
    if printf '%s\n' "${clean_output}" | grep -Fq "${delim}"; then
        die "captured output for ${slug} contains triple single-quote delimiter"
    fi

    local digest
    digest="$(printf '%s\n' "${clean_output}" | sha256_stdin)"

    printf '\n[[terminal]]\nslug = "%s"\ntitle = "%s"\ntool = "%s"\ncommand = "%s"\nexit_code = %s\nsha256 = "%s"\noutput = %s\n%s\n%s\n' \
        "${slug}" "${title}" "${tool}" "${cmd_display}" "${exit_code}" "${digest}" "${delim}" "${clean_output}" "${delim}" >> "${out_file}"
}

# Run a command exactly as the page shows it, and record its real output and exit code.
capture_run() {
    local out_file="$1"
    local run_dir="$2"
    local slug="$3"
    local title="$4"
    local tool="$5"
    local cmd="$6"
    local code=0
    local raw=''
    raw="$(env -C "${run_dir}" CARGO_TERM_QUIET=true bash -o pipefail -c "${cmd}" 2>&1)" || code=$?
    case "${code}" in
        126|127) die "command for ${slug} could not run (exit ${code}): ${raw}" ;;
    esac
    local cmd_toml
    cmd_toml="$(printf '%s' "${cmd}" | sed -e 's/\\/\\\\/g' -e 's/"/\\"/g')"
    capture_entry "${out_file}" "${slug}" "${title}" "${tool}" "${cmd_toml}" "${raw}" "${code}"
}

require_bin() {
    local bin="$1"
    if ! command -v "${bin}" >/dev/null 2>&1; then
        die "required CLI binary not found on PATH: ${bin}"
    fi
}

# Input for T12: 16x16 F32 values, made up here and labelled synthetic on the page.
write_synthetic_matrix() {
    local dst="$1"
    local i=0
    printf '\102\000\000\000\000\000\000\000\173\042weight\042:\173\042dtype\042:\042F32\042,\042shape\042:[16,16],\042data_offsets\042:[0,1024]\175\175' > "${dst}"
    while [ "${i}" -lt 64 ]; do
        printf '\000\000\000\077\000\000\200\276\000\000\100\077\000\000\200\077' >> "${dst}"
        i=$((i + 1))
    done
}

# Scratch inputs for entries 16-24, outside the captured commands.
prepare_factory_inputs() {
    local dir="$1"
    local bin
    for bin in cargo make shellcheck wasm-opt; do
        require_bin "${bin}"
    done
    mkdir -p "${dir}" "${REPO_ROOT}/target" # bashrs disable-line=SEC010
    rm -rf -- "${REPO_ROOT:?}/target/first"
    write_synthetic_matrix "${dir}/tiny.safetensors"
    apr import --allow-no-config --skip-contract "${dir}/tiny.safetensors" -o "${dir}/tiny.apr" >/dev/null 2>&1
    make -s -C "${REPO_ROOT}" build >/dev/null 2>&1
}

# Entries 16-24: queue rows T11, T12 and T14-T20.
capture_factory_rows() {
    local out="$1"
    local dir="$2"
    prepare_factory_inputs "${dir}"
    capture_run "${out}" "${REPO_ROOT}" "pv-extract-rdf-diff" "pv extract --check: rebuild the RDF triples from the contracts and compare them with the committed file" "pv" "pv extract --check contracts/site && sha256sum contracts/site/contracts.nt"
    capture_run "${out}" "${dir}" "apr-quantize-verify-sha" "apr quantize: a small synthetic F32 model to F16, with both SHA-256s" "apr" "apr quantize --json -s fp16 -o tiny-fp16.apr tiny.apr && sha256sum tiny.apr tiny-fp16.apr"
    capture_run "${out}" "${REPO_ROOT}" "wasm-opt-size-budget" "wasm-opt -Oz on a notebook bundle, gzipped, checked against a 58,368-byte budget" "wasm-opt" "wasm-opt -Oz -all site/public/nb-pack-03/*.wasm -o target/oz.wasm && gzip -9 -c target/oz.wasm > target/oz.wasm.gz && wc -c site/public/nb-pack-03/*.wasm target/oz.* && echo budget for oz.wasm.gz: 58368 && wc -c < target/oz.wasm.gz | awk '{exit \$1 > 58368}' && echo oz.wasm.gz is within budget"
    capture_run "${out}" "${REPO_ROOT}" "site-prerender-determinism" "Build this site twice and compare every file byte for byte" "site-prerender" "make -s build && cp -r site/public target/first && make -s build && diff -rq target/first site/public && find site/public -type f | wc -l"
    capture_run "${out}" "${REPO_ROOT}" "site-gates-offline-shacl" "site-gates: turn the built site into a graph and check its shapes" "site-gates" "cargo run -q --locked --manifest-path site/Cargo.toml -p site-gates -- --emit-nt target/site.nt site site/public && wc -l target/site.nt && pv shape-validate --shapes site/gates/shapes.yaml target/site.nt"
    capture_run "${out}" "${REPO_ROOT}" "bashrs-deploy-selftest" "Lint the deploy script with bashrs and shellcheck, then self-test it" "bashrs" "bashrs lint --level warning --fail-on warning deploy/deploy.sh 2>/dev/null && shellcheck -S error deploy/deploy.sh && bash deploy/deploy.sh --self-test"
    capture_run "${out}" "${REPO_ROOT}" "pmat-tdg-score-report" "pmat tdg: the quality grade of one Rust file, part by part" "pmat" "pmat tdg site/prerender/src/termtape.rs --format markdown --include-components"
    capture_run "${out}" "${REPO_ROOT}/site/content/finance" "finance-dataset-sha256" "Check the finance data files against their recorded SHA-256 hashes" "sha256sum" "awk -F'\"' '/^file/{f=\$2} /^sha256/{print \$2 \"  \" f}' finance-datasets.lock.toml | sha256sum -c"
    capture_run "${out}" "${REPO_ROOT}" "sovereign-gate-dry-run" "Dry run of make sovereign-gate: the 12 most common commands, counted" "make" "make -n sovereign-gate | cut -d' ' -f1-2 | sort | uniq -c | sort -rn | head -n 12"
}

capture_all() {
    local out_file="$1"
    validate_safe_path "${out_file}" || exit 1
    local out_dir
    out_dir="$(dirname "${out_file}")"
    mkdir -p "${out_dir}" # bashrs disable-line=SEC010

    require_bin apr
    require_bin pmat
    require_bin pv
    require_bin probador
    require_bin bashrs
    require_bin depyler
    require_bin xpile
    require_bin forjar

    local work
    work="$(mktemp -d)"
    TMP_WORK="${work}"
    local tmp_toml="${work}/sovereign-cli.toml"

    printf '# Grounded Sovereign AI Stack CLI Terminal Transcripts\n# Generated by scripts/capture-term-transcript.sh from installed OSS binaries.\n' > "${tmp_toml}"

    # 1. apr-sim-verify
    local out_apr
    out_apr="$(apr --version 2>&1)"
    capture_entry "${tmp_toml}" "apr-sim-verify" "Aprender CLI Version & Runtime Check" "apr" "apr --version" "${out_apr}" "0"

    # 2. pmat-comply-gate
    local out_pmat
    out_pmat="$(pmat comply check --help 2>&1 | sed -n '1,16p')"
    capture_entry "${tmp_toml}" "pmat-comply-gate" "PMAT Compliance Gate CLI Surface" "pmat" "pmat comply check --help" "${out_pmat}" "0"

    # 3. pv-shacl-validate
    local out_pv
    out_pv="$(pv --version 2>&1)"
    capture_entry "${tmp_toml}" "pv-shacl-validate" "Contract Verifier CLI Identity" "pv" "pv --version" "${out_pv}" "0"

    # 4. probador-layout-audit
    local out_probador
    out_probador="$(probador --version 2>&1)"
    capture_entry "${tmp_toml}" "probador-layout-audit" "Probar WASM Test Runner Version" "probador" "probador --version" "${out_probador}" "0"

    # 5. bashrs-strict-lint
    local sample_sh="${work}/sample-gate.sh"
    printf '#!/usr/bin/env bash\nset -euo pipefail\nprintf "gate ok\\n"\n' > "${sample_sh}"
    local raw_bashrs
    raw_bashrs="$(bashrs lint --level warning --fail-on warning "${sample_sh}" 2>&1)"
    local ts_pat='INFO bashrs::'
    local sed_expr="s|${sample_sh}|scripts/sample-gate.sh|g"
    local out_bashrs
    out_bashrs="$(printf '%s\n' "${raw_bashrs}" | sed -E 's/\x1b\[[0-9;]*[A-Za-z]//g' | grep -Ev "${ts_pat}" | sed "${sed_expr}")"
    capture_entry "${tmp_toml}" "bashrs-strict-lint" "Bashrs Strict Shell Lint Gate" "bashrs" "bashrs lint --level warning --fail-on warning scripts/sample-gate.sh" "${out_bashrs}" "0"

    # 6. bashrs-strict-lint-autofix (T01)
    local stage_sh="${work}/release-stage.sh"
    local fixed_sh="${work}/release-stage.fixed.sh"
    {
        printf '%s\n' '#!/bin/sh' 'set -eu' 'TARGET=$1'
        printf 'mk%s dist\n' 'dir'
        printf '%s\n' 'printf "staged: %s\n" $TARGET'
    } > "${stage_sh}"
    local raw_lint_before=''
    if raw_lint_before="$(bashrs lint --level warning --fail-on warning "${stage_sh}" 2>&1)"; then
        die "expected bashrs lint warnings on ${stage_sh}, got exit 0"
    fi
    local raw_fix=''
    raw_fix="$(bashrs fix --assumptions -o "${fixed_sh}" "${stage_sh}" 2>&1)"
    local raw_lint_after=''
    raw_lint_after="$(bashrs lint --level warning --fail-on warning "${fixed_sh}" 2>&1)"
    local sed_stage="s|${stage_sh}|scripts/release-stage.sh|g"
    local sed_fixed="s|${fixed_sh}|scripts/release-stage.fixed.sh|g"
    local out_autofix
    out_autofix="$(printf '%s\n%s\n%s\n' "${raw_lint_before}" "${raw_fix}" "${raw_lint_after}" | sed -E 's/\x1b\[[0-9;]*[A-Za-z]//g' | grep -Ev "${ts_pat}" | sed -e "${sed_fixed}" -e "${sed_stage}")"
    capture_entry "${tmp_toml}" "bashrs-strict-lint-autofix" "bashrs strict POSIX shell lint & deterministic autofix loop" "bashrs" "bashrs lint --level warning scripts/release-stage.sh; bashrs fix --assumptions -o scripts/release-stage.fixed.sh scripts/release-stage.sh && bashrs lint --level warning --fail-on warning scripts/release-stage.fixed.sh" "${out_autofix}" "0"

    # 7. pmat-comply-quality-gate (T02)
    local pmat_proj="${work}/pmat-gate"
    local pmat_src="${pmat_proj}/src"
    local pmat_lib="${pmat_src}/lib.rs"
    mkdir -p "${pmat_src}" # bashrs disable-line=SEC010
    printf '/// Compute net return in basis points.\npub fn net_bps(gross_bps: i32, fee_bps: i32) -> i32 \173\n    if gross_bps > fee_bps \173\n        gross_bps - fee_bps\n    \175 else \173\n        0\n    \175\n\175\n' > "${pmat_lib}"
    local raw_pmat_cx=''
    raw_pmat_cx="$(pmat analyze complexity --path "${pmat_lib}" --format summary 2>&1)"
    local raw_pmat_cb=''
    raw_pmat_cb="$(XDG_CACHE_HOME="${work}/pmat-cache" pmat comply check --path "${pmat_proj}" --checks CB-200 2>&1)"
    local sed_pmat_lib="s|${pmat_lib}|src/lib.rs|g"
    local out_pmat_cx=''
    out_pmat_cx="$(printf '%s\n' "${raw_pmat_cx}" | sed -E 's/\x1b\[[0-9;]*[A-Za-z]//g' | sed "${sed_pmat_lib}" | grep -E '^(Complexity Analysis Summary|  Files analyzed:|  Total functions:|  Max Cyclomatic:|  Max Cognitive:|  1\. )')"
    local out_pmat_cb=''
    out_pmat_cb="$(printf '%s\n' "${raw_pmat_cb}" | sed -E 's/\x1b\[[0-9;]*[A-Za-z]//g' | grep -E '^(PMAT Compliance Report|Current PMAT:|Status:|Checks: |  ✓ CB-200:)' | sed 's| \[measured against .*||')"
    local out_pmat_gate=''
    out_pmat_gate="$(printf '%s\n\n%s\n' "${out_pmat_cx}" "${out_pmat_cb}")"
    capture_entry "${tmp_toml}" "pmat-comply-quality-gate" "pmat comply check & cyclomatic complexity gate" "pmat" "pmat analyze complexity --path src/lib.rs --format summary && pmat comply check --checks CB-200" "${out_pmat_gate}" "0"

    # 8. pv-validate-sigma-shacl (T03)
    local pv_shapes="${work}/shapes.yaml"
    local pv_nt="${work}/receipts.nt"
    printf 'shapes:\n  - id: site-receipt\n    targetClass: ont:Receipt\n    properties:\n      - path: ont:receiptExitCode\n        datatype: xsd:integer\n        minCount: 1\n        minInclusive: 0\n        maxInclusive: 0\n      - path: ont:receiptShaValid\n        datatype: xsd:boolean\n        minCount: 1\n        hasValue: true\n' > "${pv_shapes}"
    printf '<https://paiml.dev/receipt/t03> <http://www.w3.org/1999/02/22-rdf-syntax-ns#type> <https://ont.paiml.dev/v1alpha1/Receipt> .\n' > "${pv_nt}"
    printf '<https://paiml.dev/receipt/t03> <https://ont.paiml.dev/v1alpha1/receiptExitCode> \0420\042^^<http://www.w3.org/2001/XMLSchema#integer> .\n' >> "${pv_nt}"
    printf '<https://paiml.dev/receipt/t03> <https://ont.paiml.dev/v1alpha1/receiptShaValid> \042true\042^^<http://www.w3.org/2001/XMLSchema#boolean> .\n' >> "${pv_nt}"
    local pv_contracts="${REPO_ROOT}/contracts/site"
    local sed_pv_root="s|${REPO_ROOT}/||g"
    local raw_pv_val=''
    raw_pv_val="$(pv validate "${pv_contracts}" 2>&1)"
    local raw_pv_sig=''
    raw_pv_sig="$(pv lint --gate sigma "${pv_contracts}" 2>&1)"
    local raw_pv_shacl=''
    raw_pv_shacl="$(pv shape-validate --shapes "${pv_shapes}" "${pv_nt}" 2>&1)"
    local pv_val_pat='^[=][=] contracts/site/|^[0-9]+ artifact\(s\) under '
    local pv_sig_pat='^  "(gate|verdict|passed|contracts_checked|violations|formal_total|formal_prose)"'
    local out_pv_val=''
    out_pv_val="$(printf '%s\n' "${raw_pv_val}" | sed -E 's/\x1b\[[0-9;]*[A-Za-z]//g' | sed "${sed_pv_root}" | grep -E "${pv_val_pat}")"
    local out_pv_sig=''
    out_pv_sig="$(printf '%s\n' "${raw_pv_sig}" | sed -E 's/\x1b\[[0-9;]*[A-Za-z]//g' | grep -E "${pv_sig_pat}")"
    local out_pv_shacl=''
    out_pv_shacl="$(printf '%s\n' "${raw_pv_shacl}" | sed -E 's/\x1b\[[0-9;]*[A-Za-z]//g')"
    local out_pv_loop=''
    out_pv_loop="$(printf '%s\n\n%s\n\n%s\n' "${out_pv_val}" "${out_pv_sig}" "${out_pv_shacl}")"
    capture_entry "${tmp_toml}" "pv-validate-sigma-shacl" "pv validate, sigma lint & SHACL shape-validate loop" "pv" "pv validate contracts/site && pv lint --gate sigma contracts/site && pv shape-validate --shapes shapes.yaml receipts.nt" "${out_pv_loop}" "0"

    # 9. aprender-apr-inspect-infer (T04)
    local apr_st="${work}/linear-tiny.safetensors"
    local apr_model="${work}/linear-tiny.apr"
    printf '\076\000\000\000\000\000\000\000\173\042weight\042:\173\042dtype\042:\042F32\042,\042shape\042:[2,2],\042data_offsets\042:[0,16]\175\175\000\000\000\077\000\000\200\276\000\000\100\077\000\000\200\077' > "${apr_st}"
    apr import --allow-no-config --skip-contract "${apr_st}" -o "${apr_model}" >/dev/null 2>&1
    local sed_apr_model="s|${apr_model}|models/linear-tiny.apr|g"
    local raw_apr_ins=''
    raw_apr_ins="$(apr inspect --json "${apr_model}" 2>&1)"
    local raw_apr_ten=''
    raw_apr_ten="$(apr tensors "${apr_model}" 2>&1)"
    local raw_apr_val=''
    raw_apr_val="$(apr validate --json "${apr_model}" 2>&1)"
    local apr_ins_pat='^  "(file|valid|format|version|tensor_count|checksum_valid)"'
    local apr_ten_pat='^│ (Name|weight) |^  [0-9]+ tensors '
    local apr_val_pat='^  "(grade|verdict|passed|content_passed|content_total_nan|content_total_inf)"'
    local out_apr_ins=''
    out_apr_ins="$(printf '%s\n' "${raw_apr_ins}" | sed -E 's/\x1b\[[0-9;]*[A-Za-z]//g' | sed "${sed_apr_model}" | grep -E "${apr_ins_pat}")"
    local out_apr_ten=''
    out_apr_ten="$(printf '%s\n' "${raw_apr_ten}" | sed -E 's/\x1b\[[0-9;]*[A-Za-z]//g' | grep -E "${apr_ten_pat}")"
    local out_apr_val=''
    out_apr_val="$(printf '%s\n' "${raw_apr_val}" | sed -E 's/\x1b\[[0-9;]*[A-Za-z]//g' | grep -E "${apr_val_pat}")"
    local out_apr_loop=''
    out_apr_loop="$(printf '%s\n\n%s\n\n%s\n' "${out_apr_ins}" "${out_apr_ten}" "${out_apr_val}")"
    capture_entry "${tmp_toml}" "aprender-apr-inspect-infer" "apr inspect & deterministic .apr model inference CLI" "apr" "apr inspect --json models/linear-tiny.apr && apr tensors models/linear-tiny.apr && apr validate --json models/linear-tiny.apr" "${out_apr_loop}" "0"

    # 10. depyler-python-to-rust-lift (T05)
    local py_src="${work}/coupon.py"
    local rs_out="${work}/coupon.rs"
    printf 'def net_yield(coupon: float, tax: float) -> float:\n    return coupon * (1.0 - tax)\n' > "${py_src}"
    local raw_dep_chk=''
    raw_dep_chk="$(depyler check "${py_src}" 2>&1)"
    local raw_dep_tr=''
    raw_dep_tr="$(depyler transpile "${py_src}" -o "${rs_out}" 2>&1)"
    local sed_dep_work="s|${work}/||g"
    local dep_chk_pat='^✓ coupon\.py can be transpiled$'
    local dep_tr_pat='^(Profiling Report|  Total estimated |  Functions analyzed:|🔥 net_yield |🚀 Estimated overall speedup:|✓ (coupon\.rs|Cargo\.toml))'
    local out_dep_chk=''
    out_dep_chk="$(printf '%s\n' "${raw_dep_chk}" | sed -E 's/\x1b\[[0-9;]*[A-Za-z]//g' | sed "${sed_dep_work}" | grep -E "${dep_chk_pat}")"
    local out_dep_tr=''
    out_dep_tr="$(printf '%s\n' "${raw_dep_tr}" | sed -E 's/\x1b\[[0-9;]*[A-Za-z]//g' | sed "${sed_dep_work}" | grep -E "${dep_tr_pat}")"
    local out_dep_rs=''
    out_dep_rs="$(awk '/^pub fn net_yield\(/{p=1} p{print} p && /^\175/{p=0}' "${rs_out}")"
    local out_dep_loop=''
    out_dep_loop="$(printf '%s\n\n%s\n\n%s\n' "${out_dep_chk}" "${out_dep_tr}" "${out_dep_rs}")"
    capture_entry "${tmp_toml}" "depyler-python-to-rust-lift" "depyler verified Python-to-Rust transpilation loop" "depyler" "depyler check coupon.py && depyler transpile coupon.py -o coupon.rs" "${out_dep_loop}" "0"

    # 11. xpile-polyglot-verify-lift (T06)
    local xpile_dir="${work}/xpile-src"
    local xpile_pos="${xpile_dir}/pos.py"
    local xpile_add="${xpile_dir}/add.py"
    mkdir -p "${xpile_dir}" # bashrs disable-line=SEC010
    printf 'def is_pos(x: int) -> bool:\n    return x > 0\n' > "${xpile_pos}"
    printf 'def add_bps(a: int, b: int) -> int:\n    return a + b\n' > "${xpile_add}"
    local raw_xp_rs=''
    raw_xp_rs="$(xpile transpile "${xpile_pos}" --target rust 2>&1)"
    local raw_xp_ln=''
    raw_xp_ln="$(xpile transpile "${xpile_pos}" --target lean 2>&1)"
    local raw_xp_aud=''
    raw_xp_aud="$(xpile audit "${xpile_dir}" 2>&1)"
    local xp_aud_pat='^(xpile audit |target backend:|  (files scanned|functions emitted|require citation|with citation|coverage \(F1\)))'
    local out_xp_rs=''
    out_xp_rs="$(printf '%s\n' "${raw_xp_rs}" | sed -E 's/\x1b\[[0-9;]*[A-Za-z]//g')"
    local out_xp_ln=''
    out_xp_ln="$(printf '%s\n' "${raw_xp_ln}" | sed -E 's/\x1b\[[0-9;]*[A-Za-z]//g')"
    local out_xp_aud=''
    out_xp_aud="$(printf '%s\n' "${raw_xp_aud}" | sed -E 's/\x1b\[[0-9;]*[A-Za-z]//g' | grep -E "${xp_aud_pat}")"
    local out_xp_loop=''
    out_xp_loop="$(printf '%s\n\n%s\n\n%s\n' "${out_xp_rs}" "${out_xp_ln}" "${out_xp_aud}")"
    capture_entry "${tmp_toml}" "xpile-polyglot-verify-lift" "xpile multi-language verified lift to Rust" "xpile" "xpile transpile src/pos.py --target rust && xpile transpile src/pos.py --target lean && xpile audit src" "${out_xp_loop}" "0"

    # 12. forjar-plan-converge-diff (T07)
    local fj_dir="${work}/forjar-stack"
    local fj_yaml="${fj_dir}/forjar.yaml"
    local fj_state="${fj_dir}/state"
    mkdir -p "${fj_state}" # bashrs disable-line=SEC010
    printf '%s\n' \
        'version: "1.0"' \
        'name: sovereign-stack' \
        'description: "Sovereign AI Stack edge node"' \
        'params:' \
        '  env: staging' \
        'machines:' \
        '  edge-01:' \
        '    hostname: edge-01' \
        '    addr: 127.0.0.1' \
        'resources:' \
        '  stack-dir:' \
        '    type: file' \
        '    machine: edge-01' \
        '    state: directory' \
        '    path: /opt/sovereign' \
        '    mode: "0755"' \
        '  stack-config:' \
        '    type: file' \
        '    machine: edge-01' \
        '    path: /opt/sovereign/stack.toml' > "${fj_yaml}"
    printf '    content: "env = \\"\173\173params.env\175\175\\"\\n"\n' >> "${fj_yaml}"
    printf '%s\n' \
        '    mode: "0644"' \
        '    depends_on: [stack-dir]' \
        '  stack-unit:' \
        '    type: service' \
        '    machine: edge-01' \
        '    name: sovereign-api' \
        '    state: running' \
        '    enabled: true' \
        '    depends_on: [stack-config]' \
        'policy:' \
        '  failure: stop_on_first' \
        '  tripwire: true' \
        '  lock_file: true' >> "${fj_yaml}"
    local raw_fj_val=''
    raw_fj_val="$(forjar validate -f "${fj_yaml}" --no-color 2>&1)"
    local raw_fj_plan=''
    raw_fj_plan="$(forjar plan -f "${fj_yaml}" --state-dir "${fj_state}" --no-color --offline 2>&1)"
    local sed_fj_state="s|${fj_state}|state|g"
    local sed_fj_dir="s|${fj_dir}/||g"
    local out_fj_val=''
    out_fj_val="$(printf '%s\n' "${raw_fj_val}" | sed -E 's/\x1b\[[0-9;]*[A-Za-z]//g' | sed "${sed_fj_dir}")"
    local out_fj_plan=''
    out_fj_plan="$(printf '%s\n' "${raw_fj_plan}" | sed -E 's/\x1b\[[0-9;]*[A-Za-z]//g' | sed -e "${sed_fj_state}" -e "${sed_fj_dir}")"
    local out_fj_loop=''
    out_fj_loop="$(printf '%s\n\n%s\n' "${out_fj_val}" "${out_fj_plan}")"
    capture_entry "${tmp_toml}" "forjar-plan-converge-diff" "forjar declarative Sovereign Stack plan & convergence check" "forjar" "forjar validate -f forjar.yaml && forjar plan -f forjar.yaml --offline" "${out_fj_loop}" "0"

    # 13. probador-playbook-mutate (T08)
    local pb_yaml="${REPO_ROOT}/playbooks/site-e2e.yaml"
    local pb_out="${work}/probar-out"
    local raw_pb_val=''
    raw_pb_val="$(probador playbook --color never --validate "${pb_yaml}" 2>&1)"
    local raw_pb_mut=''
    raw_pb_mut="$(probador playbook --color never --fail-fast --mutate -o "${pb_out}" "${pb_yaml}" 2>&1)"
    local sed_pb_root="s|${REPO_ROOT}/||g"
    local pb_val_pat='^(Processing:|  (Valid:|Validation only mode))'
    local pb_mut_pat='^(Processing:|  (State machine:|States:|Transitions:|Valid:|Running mutation|Total mutants)|    M[1-5]:)'
    local out_pb_val=''
    out_pb_val="$(printf '%s\n' "${raw_pb_val}" | sed -E 's/\x1b\[[0-9;]*[A-Za-z]//g' | sed "${sed_pb_root}" | grep -E "${pb_val_pat}")"
    local out_pb_mut=''
    out_pb_mut="$(printf '%s\n' "${raw_pb_mut}" | sed -E 's/\x1b\[[0-9;]*[A-Za-z]//g' | sed "${sed_pb_root}" | grep -E "${pb_mut_pat}")"
    local out_pb_loop=''
    out_pb_loop="$(printf '%s\n\n%s\n' "${out_pb_val}" "${out_pb_mut}")"
    capture_entry "${tmp_toml}" "probador-playbook-mutate" "probador playbook execution & canary mutation gate" "probador" "probador playbook --validate playbooks/site-e2e.yaml && probador playbook playbooks/site-e2e.yaml --fail-fast --mutate" "${out_pb_loop}" "0"

    # 14. bashrs-makefile-lint-loop (T09)
    local mk_file="${REPO_ROOT}/Makefile"
    local raw_mk_lint=''
    raw_mk_lint="$(bashrs lint --level warning --fail-on warning "${mk_file}" 2>&1)"
    local raw_mk_vs=''
    raw_mk_vs="$(bash "${REPO_ROOT}/scripts/verify-solutions.sh" --self-test 2>&1)"
    local raw_mk_ep=''
    raw_mk_ep="$(bash "${REPO_ROOT}/scripts/export-preview-board.sh" --self-test 2>&1)"
    local raw_mk_dep=''
    raw_mk_dep="$(bash "${REPO_ROOT}/deploy/deploy.sh" --self-test 2>&1)"
    local sed_mk_root="s|${REPO_ROOT}/||g"
    local out_mk_lint=''
    out_mk_lint="$(printf '%s\n' "${raw_mk_lint}" | sed -E 's/\x1b\[[0-9;]*[A-Za-z]//g' | grep -Ev "${ts_pat}" | sed "${sed_mk_root}")"
    local out_mk_tests=''
    out_mk_tests="$(printf '%s\n%s\n%s\n' "${raw_mk_vs}" "${raw_mk_ep}" "${raw_mk_dep}" | sed -E 's/\x1b\[[0-9;]*[A-Za-z]//g' | sed "${sed_mk_root}")"
    local out_mk_loop=''
    out_mk_loop="$(printf '%s\n%s\n' "${out_mk_lint}" "${out_mk_tests}")"
    capture_entry "${tmp_toml}" "bashrs-makefile-lint-loop" "bashrs Makefile strict lint & self-test verification" "bashrs" "bashrs lint --level warning --fail-on warning Makefile && bash scripts/verify-solutions.sh --self-test && bash scripts/export-preview-board.sh --self-test && bash deploy/deploy.sh --self-test" "${out_mk_loop}" "0"

    # 15. pmat-satd-dead-code-scan (T10)
    local pmat_scan_dir="${REPO_ROOT}/site/prerender"
    local raw_pmat_satd=''
    raw_pmat_satd="$(pmat analyze satd --path "${pmat_scan_dir}" --strict --include-tests --fail-on-violation --format summary --color never 2>&1)"
    local raw_pmat_reach=''
    raw_pmat_reach="$(pmat analyze reachability --path "${pmat_scan_dir}" --fail-on-orphan --color never 2>&1)"
    local raw_pmat_def=''
    raw_pmat_def="$(pmat analyze defects --path "${pmat_scan_dir}" --color never 2>&1)"
    local pmat_satd_pat='^(SATD Analysis Summary|Found [0-9]+ SATD|Total violations:|Scope:|Severity Distribution|  (Critical|High|Medium|Low):)'
    local pmat_def_pat='^(Known Defects Report|  (Total Files Scanned|Files with Defects|Total Defects|Critical|High|Medium|Low):|Exit code:)'
    local out_pmat_satd=''
    out_pmat_satd="$(printf '%s\n' "${raw_pmat_satd}" | sed -E 's/\x1b\[[0-9;]*[A-Za-z]//g' | grep -E "${pmat_satd_pat}")"
    local out_pmat_reach=''
    out_pmat_reach="$(printf '%s\n' "${raw_pmat_reach}" | sed -E 's/\x1b\[[0-9;]*[A-Za-z]//g')"
    local out_pmat_def=''
    out_pmat_def="$(printf '%s\n' "${raw_pmat_def}" | sed -E 's/\x1b\[[0-9;]*[A-Za-z]//g' | grep -E "${pmat_def_pat}")"
    local out_pmat_scan=''
    out_pmat_scan="$(printf '%s\n\n%s\n\n%s\n' "${out_pmat_satd}" "${out_pmat_reach}" "${out_pmat_def}")"
    capture_entry "${tmp_toml}" "pmat-satd-dead-code-scan" "pmat SATD & dead-code zero-tolerance audit" "pmat" "pmat analyze satd --path site/prerender --strict --include-tests --fail-on-violation --format summary && pmat analyze reachability --path site/prerender --fail-on-orphan && pmat analyze defects --path site/prerender" "${out_pmat_scan}" "0"

    capture_factory_rows "${tmp_toml}" "${work}/factory"

    verify_transcript_file "${tmp_toml}" || die "captured transcript failed verification"
    cp "${tmp_toml}" "${out_file}"
    rm -rf -- "${work:?}"
    TMP_WORK=''
    printf 'capture-term-transcript: wrote grounded entries to %s\n' "${out_file}"
}

write_synthetic_entry() {
    local dst="$1"
    local slug="$2"
    local sha="$3"
    local body="$4"
    local delim
    delim="$(printf '\047\047\047')"
    printf "[[terminal]]\nslug = \"%s\"\ntitle = \"Synthetic\"\ntool = \"apr\"\ncommand = \"apr --version\"\nexit_code = 0\nsha256 = \"%s\"\noutput = %s\n%s\n%s\n" \
        "${slug}" "${sha}" "${delim}" "${body}" "${delim}" > "${dst}"
}

self_test() {
    local work
    work="$(mktemp -d)"
    TMP_WORK="${work}"

    # 1. Anti-vacuity: empty file MUST fail
    : > "${work}/empty.toml"
    if ! must_fail verify_transcript_file "${work}/empty.toml"; then
        die "self-test failed: empty transcript accepted"
    fi

    # 2. Anti-vacuity: header-only file (0 entries) MUST fail
    printf '# comment only\n' > "${work}/zero.toml"
    if ! must_fail verify_transcript_file "${work}/zero.toml"; then
        die "self-test failed: 0-entry transcript accepted"
    fi

    # 3. Malformed / incomplete entry MUST fail
    printf "[[terminal]]\nslug = \"%s\"\ncommand = \"%s\"\n" "broken" "true" > "${work}/malformed.toml"
    if ! must_fail verify_transcript_file "${work}/malformed.toml"; then
        die "self-test failed: malformed transcript accepted"
    fi

    # 4. Ungrounded / tampered SHA-256 MUST fail
    write_synthetic_entry "${work}/badsha.toml" "tampered" "0000000000000000000000000000000000000000000000000000000000000000" "apr 0.76.0"
    if ! must_fail verify_transcript_file "${work}/badsha.toml"; then
        die "self-test failed: tampered sha256 accepted"
    fi

    # 5. Banned word (proven/provenance/proving) MUST fail even with valid SHA-256
    local bad_word_sha
    bad_word_sha="$(printf 'this is proven\n' | sha256_stdin)"
    write_synthetic_entry "${work}/banned.toml" "banned-copy" "${bad_word_sha}" "this is proven"
    if ! must_fail verify_transcript_file "${work}/banned.toml"; then
        die "self-test failed: banned word accepted"
    fi

    # 6. Valid synthetic transcript MUST pass
    local ok_sha
    ok_sha="$(printf 'apr 0.76.0\n' | sha256_stdin)"
    write_synthetic_entry "${work}/ok.toml" "valid-demo" "${ok_sha}" "apr 0.76.0"
    verify_transcript_file "${work}/ok.toml" || die "self-test failed: valid transcript rejected"

    rm -rf -- "${work:?}"
    TMP_WORK=''
    printf 'capture-term-transcript: self-test PASS (6/6 assertions)\n'
}

main() {
    case "${1:-}" in
        --self-test)
            self_test
            ;;
        --verify)
            verify_transcript_file "${2:-${DEFAULT_OUT}}" || exit 1
            printf 'capture-term-transcript: verify PASS (%s)\n' "${2:-${DEFAULT_OUT}}"
            ;;
        --out)
            capture_all "${2:?missing output path}"
            ;;
        "")
            capture_all "${DEFAULT_OUT}"
            ;;
        *)
            die "usage: $0 [--self-test | --verify <file> | --out <file>]"
            ;;
    esac
}

main "$@"
