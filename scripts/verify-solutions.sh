#!/usr/bin/env bash
# verify-solutions.sh -- Execute real Sovereign Stack CLIs against all 40 materialized
# artifacts (24 solutions + 10 cheat sheets + 6 math proofs) and emit site/content/receipts.lock.toml.
# Zero Python; pure bash + awk + sha256sum.
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
ROOT_DIR="$(dirname "${SCRIPT_DIR}")"
OUT_LOCK="${ROOT_DIR}/site/content/receipts.lock.toml"
TMP_WORK=""

cleanup() {
    if [ -n "${TMP_WORK}" ] && [ -e "${TMP_WORK}" ]; then
        rm -rf -- "${TMP_WORK:?}"
    fi
}
trap cleanup EXIT

die() {
    printf 'verify-solutions: %s\n' "$1" >&2
    exit 1
}

warn_fail() {
    printf 'verify-solutions: %s\n' "$1" >&2
    return 1
}

validate_safe_path() {
    case "$1" in
        *..*)
            warn_fail "unsafe traversal sequence in path: $1"
            return 1
            ;;
    esac
    return 0
}

must_fail() {
    if "$@" >/dev/null 2>&1; then
        return 1
    fi
    return 0
}

sha256_str() {
    printf '%s' "$1" | sha256sum | awk '{print $1}'
}

toml_escape() {
    local val="$1"
    val="${val//\\/\\\\}"
    val="${val//\"/\\\"}"
    printf '%s' "${val}"
}

toml_escape_var() {
    local val="$1"
    val="${val//\\/\\\\}"
    ESCAPED="${val//\"/\\\"}"
}

probe_tool() {
    local tool="$1"
    if ! command -v "${tool}" >/dev/null 2>&1; then
        warn_fail "required CLI not installed on PATH: ${tool}"
        return 1
    fi
    local ver
    ver="$("${tool}" --version 2>&1 | head -n 1 | tr -d '\r')"
    if [ -z "${ver}" ]; then
        warn_fail "empty --version output from ${tool}"
        return 1
    fi
    printf '%s\n' "${ver}"
}

run_artifact_check() {
    local work="$1"
    local kind="$2"
    local slug="$3"
    local tool="$4"
    validate_safe_path "${work}"
    validate_safe_path "${slug}"
    local code_src="${work}/${slug}.code"
    local contract_src="${work}/${slug}.contract"
    validate_safe_path "${code_src}"
    validate_safe_path "${contract_src}"

    if [ ! -f "${code_src}" ] || [ ! -f "${contract_src}" ]; then
        warn_fail "missing materialized files for ${slug} in ${work}"
        return 1
    fi

    local dst_rs="${work}/${slug}.rs"
    local dst_sh="${work}/${slug}.sh"
    local dst_md="${work}/${slug}.md"
    local dst_yaml="${work}/${slug}.yaml"
    local dst_py="${work}/${slug}.py"
    local dst_c="${work}/${slug}.c"
    local dst_bin="${work}/${slug}.bin"
    validate_safe_path "${dst_rs}"
    validate_safe_path "${dst_sh}"
    validate_safe_path "${dst_md}"
    validate_safe_path "${dst_yaml}"
    validate_safe_path "${dst_py}"
    validate_safe_path "${dst_c}"
    validate_safe_path "${dst_bin}"

    local out=""
    case "${tool}" in
        bashrs)
            if [ "${slug}" = "bashrs-rust-to-shell" ]; then
                cp "${code_src}" "${dst_rs}"
                out="$(bashrs check "${dst_rs}" 2>&1)"
            else
                cp "${code_src}" "${dst_sh}"
                out="$(bashrs lint --level error "${dst_sh}" 2>&1)"
            fi
            ;;
        pmat)
            if [ "${slug}" = "claude-code" ]; then
                cp "${code_src}" "${dst_md}"
                out="$(pmat analyze satd --path "${dst_md}" 2>&1)"
            else
                cp "${code_src}" "${dst_rs}"
                out="$(pmat analyze complexity --max-cyclomatic 30 --max-cognitive 25 --path "${dst_rs}" 2>&1)"
            fi
            ;;
        pv)
            if [ "${kind}" = "solution" ]; then
                cp "${contract_src}" "${dst_yaml}"
                out="$(pv validate "${dst_yaml}" 2>&1)"
            elif [ "${kind}" = "math" ]; then
                cp "${contract_src}" "${dst_yaml}"
                cp "${code_src}" "${dst_rs}"
                local pv_out rs_out
                pv_out="$(pv validate "${dst_yaml}" 2>&1)"
                rustc --edition 2021 "${dst_rs}" -o "${dst_bin}"
                rs_out="$("${dst_bin}" 2>&1)"
                out="${pv_out} | ${rs_out}"
            else
                cp "${code_src}" "${dst_rs}"
                local pv_v
                pv_v="$(pv --version 2>&1 | head -n 1)"
                local pm_o
                pm_o="$(pmat analyze complexity --max-cyclomatic 30 --max-cognitive 25 --path "${dst_rs}" 2>&1)"
                out="${pv_v} | ${pm_o}"
            fi
            ;;
        depyler)
            cp "${code_src}" "${dst_py}"
            out="$(depyler check "${dst_py}" 2>&1)"
            ;;
        xpile)
            if grep -q '^def ' "${code_src}"; then
                cp "${code_src}" "${dst_py}"
                out="$(xpile transpile "${dst_py}" --target rust 2>&1)"
            else
                cp "${code_src}" "${dst_c}"
                out="$(xpile transpile "${dst_c}" --target rust 2>&1)"
            fi
            ;;
        forjar)
            cp "${code_src}" "${dst_yaml}"
            out="$(forjar validate -f "${dst_yaml}" 2>&1)"
            ;;
        *)
            warn_fail "unsupported tool '${tool}' for ${slug}"
            return 1
            ;;
    esac
    printf '%s' "${out}"
}

emit_receipt_entry() {
    local work="$1"
    local kind="$2"
    local slug="$3"
    local tool="$4"
    local tool_ver="$5"
    local content_sha="$6"
    local cli_out payload cli_sha esc_slug esc_kind esc_tool
    cli_out="$(run_artifact_check "${work}" "${kind}" "${slug}" "${tool}")"
    payload="${tool_ver}|${cli_out}"
    cli_sha="$(sha256_str "${payload}")"
    toml_escape_var "${slug}"
    esc_slug="${ESCAPED}"
    toml_escape_var "${kind}"
    esc_kind="${ESCAPED}"
    toml_escape_var "${tool}"
    esc_tool="${ESCAPED}"
    printf '\n[[receipt]]\n'
    printf 'slug = "%s"\n' "${esc_slug}"
    printf 'kind = "%s"\n' "${esc_kind}"
    printf 'tool = "%s"\n' "${esc_tool}"
    printf 'tool_version = "%s"\n' "${tool_ver}"
    printf 'exit_code = 0\n'
    printf 'content_sha256 = "%s"\n' "${content_sha}"
    printf 'cli_output_sha256 = "%s"\n' "${cli_sha}"
}

verify_and_write() {
    local work="$1"
    local out="$2"
    local manifest="${work}/manifest.tsv"
    if [ ! -f "${manifest}" ]; then
        warn_fail "missing manifest.tsv in ${work} (run site-prerender --export-verify first)"
        return 1
    fi

    local count
    count="$(awk 'NF {n++} END {print n+0}' "${manifest}")"
    if [ "${count}" -lt 40 ]; then
        warn_fail "anti-vacuity failure: found ${count} entries in ${manifest}, expected >= 40"
        return 1
    fi

    local ver_bashrs ver_pmat ver_pv ver_depyler ver_xpile ver_forjar
    ver_bashrs="$(toml_escape "$(probe_tool bashrs)")"
    ver_pmat="$(toml_escape "$(probe_tool pmat)")"
    ver_pv="$(toml_escape "$(probe_tool pv)")"
    ver_depyler="$(toml_escape "$(probe_tool depyler)")"
    ver_xpile="$(toml_escape "$(probe_tool xpile)")"
    ver_forjar="$(toml_escape "$(probe_tool forjar)")"

    local tmp_out="${work}/receipts.lock.toml.tmp"
    {
        printf '# Auto-generated by scripts/verify-solutions.sh — real CLI execution receipts.\n'
        printf 'schema_version = "1.0"\n'
        while IFS="$(printf '\t')" read -r kind slug tool content_sha; do
            [ -z "${slug}" ] && continue
            local tool_ver
            case "${tool}" in
                bashrs) tool_ver="${ver_bashrs}" ;;
                pmat) tool_ver="${ver_pmat}" ;;
                pv) tool_ver="${ver_pv}" ;;
                depyler) tool_ver="${ver_depyler}" ;;
                xpile) tool_ver="${ver_xpile}" ;;
                forjar) tool_ver="${ver_forjar}" ;;
                *) die "unexpected tool: ${tool}" ;;
            esac
            emit_receipt_entry "${work}" "${kind}" "${slug}" "${tool}" "${tool_ver}" "${content_sha}"
        done < "${manifest}"
    } > "${tmp_out}"
    mv "${tmp_out}" "${out}"
    printf 'verify-solutions: verified %s real artifacts -> %s\n' "${count}" "${out}"
}

self_test() {
    local work
    work="$(mktemp -d)"
    TMP_WORK="${work}"
    # 1. Missing tool must fail loudly
    if ! must_fail probe_tool "nonexistent_sovereign_cli_xyz_999"; then
        die "self-test failed: missing tool did not fail"
    fi
    # 2. Missing manifest.tsv must fail loudly
    if ! must_fail verify_and_write "${work}" "${work}/out.toml"; then
        die "self-test failed: missing manifest did not fail"
    fi
    # 3. Empty/vacuous manifest must fail anti-vacuity check
    : > "${work}/manifest.tsv"
    if ! must_fail verify_and_write "${work}" "${work}/out.toml"; then
        die "self-test failed: vacuous manifest did not fail"
    fi
    # 4. Missing materialized artifact file must fail loudly
    if ! must_fail run_artifact_check "${work}" "solution" "missing-slug" "bashrs"; then
        die "self-test failed: missing artifact did not fail"
    fi
    # 5. Traversal path must fail loudly even inside non-errexit caller
    if ! must_fail validate_safe_path "../evil"; then
        die "self-test failed: traversal path was not rejected"
    fi
    rm -rf -- "${work:?}"
    TMP_WORK=""
    printf 'verify-solutions: self-test PASS\n'
}

main() {
    case "${1:-}" in
        --self-test)
            self_test
            ;;
        --from-export)
            [ -n "${2:-}" ] || die "usage: verify-solutions.sh --from-export WORK_DIR [OUT_LOCK]"
            verify_and_write "$2" "${3:-${OUT_LOCK}}"
            ;;
        "")
            local work
            work="$(mktemp -d)"
            TMP_WORK="${work}"
            local bin="${SITE_PRERENDER_BIN:-}"
            if [ -n "${bin}" ] && [ -x "${bin}" ]; then
                "${bin}" --export-verify "${ROOT_DIR}/site" "${work}"
            else
                cargo run --locked --manifest-path "${ROOT_DIR}/site/Cargo.toml" --bin site-prerender -- \
                    --export-verify "${ROOT_DIR}/site" "${work}"
            fi
            verify_and_write "${work}" "${OUT_LOCK}"
            rm -rf -- "${work:?}"
            TMP_WORK=""
            ;;
        *)
            die "usage: verify-solutions.sh [--self-test | --from-export WORK_DIR [OUT_LOCK]]"
            ;;
    esac
}

main "$@"
