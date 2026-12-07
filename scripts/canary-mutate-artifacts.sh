#!/usr/bin/env bash
# canary-mutate-artifacts.sh -- < 15s 6/6 canary artifact mutation harness (zero Python).
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_ROOT="$(dirname "${SCRIPT_DIR}")"
TMP_WORK=''
MAX_SECONDS=15

cleanup() {
    if [ -n "${TMP_WORK}" ] && [ -e "${TMP_WORK}" ]; then
        rm -rf -- "${TMP_WORK:?}"
    fi
}
trap cleanup EXIT

err() {
    printf 'canary-mutate: %s\n' "$1" >&2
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

check_wasm_valid() {
    local wasm_file="$1"
    validate_safe_path "${wasm_file}" || return 1
    if [ ! -s "${wasm_file}" ]; then
        err "anti-vacuity: missing or empty wasm file: ${wasm_file}"
        return 1
    fi
    if ! command -v node >/dev/null 2>&1; then
        err "node not found on PATH"
        return 1
    fi
    node -e 'const fs = require("fs"); if (!WebAssembly.validate(fs.readFileSync(process.argv[1]))) process.exit(1);' "${wasm_file}"
}

check_apr_sha256sums() {
    local dir="$1"
    validate_safe_path "${dir}" || return 1
    local sums_file="${dir}/SHA256SUMS"
    if [ ! -s "${sums_file}" ]; then
        err "anti-vacuity: missing or empty SHA256SUMS in ${dir}"
        return 1
    fi
    local sha_pat='^[0-9a-f]{64}[[:space:]]+'
    local line_count
    line_count="$(grep -Ec "${sha_pat}" "${sums_file}" || true)"
    if [ "${line_count}" -eq 0 ]; then
        err "anti-vacuity: 0 checksum rows in ${sums_file}"
        return 1
    fi
    local prev_dir="${PWD}"
    cd "${dir}" || return 1
    local rc=0
    sha256sum -c SHA256SUMS >/dev/null 2>&1 || rc=1
    cd "${prev_dir}" || return 1
    return "${rc}"
}

verify_manifest_row() {
    local dir="$1"
    local name="$2"
    local expected="$3"
    local full="${dir}/${name}"
    if [ ! -f "${full}" ]; then
        err "manifest file missing: ${full}"
        return 1
    fi
    local actual
    actual="$(sha256sum "${full}" | awk '{print $1}')"
    if [ "${actual}" != "${expected}" ]; then
        err "manifest sha256 mismatch for ${name}"
        return 1
    fi
    return 0
}

check_vendor_manifest() {
    local dir="$1"
    validate_safe_path "${dir}" || return 1
    local manifest="${dir}/MANIFEST.toml"
    if [ ! -s "${manifest}" ]; then
        err "anti-vacuity: missing or empty MANIFEST.toml in ${dir}"
        return 1
    fi
    local awk_rows='/^\[sha256\]$/{in_s=1;next} /^\[/{in_s=0;next} in_s && /^"[^"]+"[[:space:]]*=[[:space:]]*"[0-9a-f]{64}"$/{k=$0;sub(/^"/,"",k);sub(/".*/,"",k);v=$0;sub(/.*=[[:space:]]*"/,"",v);sub(/"$/,"",v);print k "\t" v}'
    local rows
    rows="$(awk "${awk_rows}" "${manifest}")"
    if [ "${#rows}" -eq 0 ]; then
        err "anti-vacuity: 0 sha256 entries in ${manifest}"
        return 1
    fi
    local count=0
    local name=''
    local expected=''
    while IFS=$'\t' read -r name expected; do
        [ -z "${name}" ] && continue
        verify_manifest_row "${dir}" "${name}" "${expected}" || return 1
        count=$((count + 1))
    done <<< "${rows}"
    if [ "${count}" -eq 0 ]; then
        err "anti-vacuity: 0 manifest files verified in ${dir}"
        return 1
    fi
    return 0
}

check_zero_js_dir() {
    local dir="$1"
    validate_safe_path "${dir}" || return 1
    if [ ! -d "${dir}" ]; then
        err "missing html dir: ${dir}"
        return 1
    fi
    local files
    files="$(find "${dir}" -type f -name '*.html' | LC_ALL=C sort)"
    if [ "${#files}" -eq 0 ]; then
        err "anti-vacuity: 0 html files checked in ${dir}"
        return 1
    fi
    local f=''
    while IFS= read -r f; do
        [ -z "${f}" ] && continue
        if grep -Eiq '<script' "${f}"; then
            err "zero-JS violation: <script> found in ${f}"
            return 1
        fi
    done <<< "${files}"
    return 0
}

check_proof_first_dir() {
    local dir="$1"
    validate_safe_path "${dir}" || return 1
    if [ ! -d "${dir}" ]; then
        err "missing copy dir: ${dir}"
        return 1
    fi
    local files
    files="$(find "${dir}" -type f | LC_ALL=C sort)"
    if [ "${#files}" -eq 0 ]; then
        err "anti-vacuity: 0 files checked for proof-first in ${dir}"
        return 1
    fi
    local f=''
    while IFS= read -r f; do
        [ -z "${f}" ] && continue
        if grep -Eiq 'proven|provenance|proving' "${f}"; then
            err "proof-first violation: banned word found in ${f}"
            return 1
        fi
    done <<< "${files}"
    return 0
}

run_canary_suite() {
    local start_s
    start_s="$(date +%s)"
    local work
    work="$(mktemp -d)"
    TMP_WORK="${work}"

    local killed=0
    local total=6

    # Mutant 1: corrupt WASM magic/section -> WebAssembly.validate() fails
    local m1_dir="${work}/m1"
    mkdir -p "${m1_dir}" # bashrs disable-line=SEC010
    tar -xzf "${REPO_ROOT}/site/vendor/termsim/bundle.tar.gz" -C "${m1_dir}" # bashrs disable-line=SEC010
    check_wasm_valid "${m1_dir}/termsim_web_bg.wasm" || die "M1 baseline failed: valid termsim_web_bg.wasm rejected"
    printf 'BAD!' | dd of="${m1_dir}/termsim_web_bg.wasm" bs=1 count=4 conv=notrunc status=none
    if must_fail check_wasm_valid "${m1_dir}/termsim_web_bg.wasm"; then
        killed=$((killed + 1))
        printf 'canary-mutate: [1/6] KILLED corrupt-wasm-magic\n'
    else
        err "[1/6] SURVIVED corrupt-wasm-magic"
    fi

    # Mutant 2: corrupt .apr SHA-256 -> SHA256SUMS check fails
    local m2_dir="${work}/m2"
    mkdir -p "${m2_dir}" # bashrs disable-line=SEC010
    cp "${REPO_ROOT}"/site/assets/games-apr/*.apr "${REPO_ROOT}/site/assets/games-apr/SHA256SUMS" "${m2_dir}/"
    check_apr_sha256sums "${m2_dir}" || die "M2 baseline failed: valid games-apr SHA256SUMS rejected"
    printf 'X' >> "${m2_dir}/game-baseline.apr"
    if must_fail check_apr_sha256sums "${m2_dir}"; then
        killed=$((killed + 1))
        printf 'canary-mutate: [2/6] KILLED corrupt-apr-sha256\n'
    else
        err "[2/6] SURVIVED corrupt-apr-sha256"
    fi

    # Mutant 3: corrupt MANIFEST.toml SHA-256 -> manifest check fails
    local m3_dir="${work}/m3"
    mkdir -p "${m3_dir}" # bashrs disable-line=SEC010
    tar -xzf "${REPO_ROOT}/site/vendor/termsim/bundle.tar.gz" -C "${m3_dir}" # bashrs disable-line=SEC010
    cp "${REPO_ROOT}/site/vendor/termsim/MANIFEST.toml" "${m3_dir}/MANIFEST.toml"
    check_vendor_manifest "${m3_dir}" || die "M3 baseline failed: valid termsim MANIFEST.toml rejected"
    sed -i 's/"termsim_web_bg.wasm" = "[0-9a-f]*"/"termsim_web_bg.wasm" = "0000000000000000000000000000000000000000000000000000000000000000"/' "${m3_dir}/MANIFEST.toml"
    if must_fail check_vendor_manifest "${m3_dir}"; then
        killed=$((killed + 1))
        printf 'canary-mutate: [3/6] KILLED corrupt-manifest-sha256\n'
    else
        err "[3/6] SURVIVED corrupt-manifest-sha256"
    fi

    # Mutant 4: inject <script>alert(1)</script> -> zero-JS check fails
    local m4_dir="${work}/m4"
    mkdir -p "${m4_dir}" # bashrs disable-line=SEC010
    printf '<!doctype html><html lang="en"><body><h1>Static Board</h1></body></html>\n' > "${m4_dir}/index.html"
    check_zero_js_dir "${m4_dir}" || die "M4 baseline failed: clean zero-JS HTML rejected"
    printf '<script>alert(1)</script>\n' >> "${m4_dir}/index.html"
    if must_fail check_zero_js_dir "${m4_dir}"; then
        killed=$((killed + 1))
        printf 'canary-mutate: [4/6] KILLED inject-script-tag\n'
    else
        err "[4/6] SURVIVED inject-script-tag"
    fi

    # Mutant 5: inject banned "proven" word -> proof-first check fails
    local m5_dir="${work}/m5"
    mkdir -p "${m5_dir}" # bashrs disable-line=SEC010
    cp "${REPO_ROOT}/site/content/terminals/sovereign-cli.toml" "${m5_dir}/sovereign-cli.toml"
    check_proof_first_dir "${m5_dir}" || die "M5 baseline failed: clean sovereign-cli.toml rejected"
    printf '# proven claim\n' >> "${m5_dir}/sovereign-cli.toml"
    if must_fail check_proof_first_dir "${m5_dir}"; then
        killed=$((killed + 1))
        printf 'canary-mutate: [5/6] KILLED inject-banned-proven\n'
    else
        err "[5/6] SURVIVED inject-banned-proven"
    fi

    # Mutant 6: corrupt board-receipt-v1 git_sha non-hex -> receipt validator fails
    local m6_dir="${work}/m6"
    "${SCRIPT_DIR}/export-preview-board.sh" --out "${m6_dir}" >/dev/null
    local receipt_file="${m6_dir}/term/apr-sim-verify/receipt.json"
    "${SCRIPT_DIR}/export-preview-board.sh" --verify-receipt "${receipt_file}" || die "M6 baseline failed: valid receipt rejected"
    sed -i 's/"git_sha": "[^"]*"/"git_sha": "not-hex-zzzzzzzz"/' "${receipt_file}"
    if must_fail "${SCRIPT_DIR}/export-preview-board.sh" --verify-receipt "${receipt_file}"; then
        killed=$((killed + 1))
        printf 'canary-mutate: [6/6] KILLED corrupt-receipt-git-sha\n'
    else
        err "[6/6] SURVIVED corrupt-receipt-git-sha"
    fi

    rm -rf -- "${work:?}"
    TMP_WORK=''

    local end_s
    end_s="$(date +%s)"
    local elapsed
    elapsed=$((end_s - start_s))
    printf 'canary-mutate: %s/%s mutants killed in %ss (budget <%ss)\n' "${killed}" "${total}" "${elapsed}" "${MAX_SECONDS}"
    if [ "${killed}" -ne "${total}" ]; then
        die "mutation kill-rate ${killed}/${total} below 100%"
    fi
    if [ "${elapsed}" -ge "${MAX_SECONDS}" ]; then
        die "elapsed ${elapsed}s exceeded <${MAX_SECONDS}s budget"
    fi
}

self_test() {
    local work
    work="$(mktemp -d)"
    TMP_WORK="${work}"
    mkdir -p "${work}/empty" # bashrs disable-line=SEC010

    # Anti-vacuity assertions: 0 files checked MUST fail on every checker
    if ! must_fail check_wasm_valid "${work}/empty/missing.wasm"; then
        die "self-test failed: missing wasm accepted"
    fi
    if ! must_fail check_apr_sha256sums "${work}/empty"; then
        die "self-test failed: empty SHA256SUMS dir accepted"
    fi
    if ! must_fail check_vendor_manifest "${work}/empty"; then
        die "self-test failed: empty MANIFEST dir accepted"
    fi
    if ! must_fail check_zero_js_dir "${work}/empty"; then
        die "self-test failed: 0 HTML files accepted"
    fi
    if ! must_fail check_proof_first_dir "${work}/empty"; then
        die "self-test failed: 0 copy files accepted"
    fi

    rm -rf -- "${work:?}"
    TMP_WORK=''
    printf 'canary-mutate: anti-vacuity self-test PASS (5/5 assertions)\n'

    run_canary_suite
}

main() {
    case "${1:-}" in
        --self-test)
            self_test
            ;;
        "")
            run_canary_suite
            ;;
        *)
            die "usage: $0 [--self-test]"
            ;;
    esac
}

main "$@"
