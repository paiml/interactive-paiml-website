#!/usr/bin/env bash
# export-preview-board.sh -- Export board-receipt-v1 items under out/board/{sim,game,term}/<slug>/.
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_ROOT="$(dirname "${SCRIPT_DIR}")"
DEFAULT_OUT="${REPO_ROOT}/out/board"
BOARD_FACTS_JSON="${BOARD_FACTS_JSON:-}"
BOARD_SHACL_CONFORMS="${BOARD_SHACL_CONFORMS:-null}"
BOARD_COVERAGE_PCT="${BOARD_COVERAGE_PCT:-null}"
BOARD_PROBAR_E2E_PASS="${BOARD_PROBAR_E2E_PASS:-null}"
BOARD_LAYOUT_DEFECTS="${BOARD_LAYOUT_DEFECTS:-null}"
BOARD_BOOT_MS="${BOARD_BOOT_MS:-null}"
BOARD_FRAME_P50_MS="${BOARD_FRAME_P50_MS:-null}"
BOARD_FRAME_P95_MS="${BOARD_FRAME_P95_MS:-null}"
BOARD_MUTATION_KILLED="${BOARD_MUTATION_KILLED:-null}"
BOARD_MUTATION_TOTAL="${BOARD_MUTATION_TOTAL:-null}"
TMP_WORK=''

cleanup() {
    if [ -n "${TMP_WORK}" ] && [ -e "${TMP_WORK}" ]; then
        rm -rf -- "${TMP_WORK:?}"
    fi
}
trap cleanup EXIT

err() {
    printf 'export-preview-board: %s\n' "$1" >&2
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

valid_slug() {
    local slug="$1"
    local len="${#slug}"
    if [ "${len}" -lt 1 ] || [ "${len}" -gt 64 ]; then
        return 1
    fi
    local pat='^[a-z0-9_-]+$'
    if printf '%s' "${slug}" | grep -Eq "${pat}"; then
        return 0
    fi
    return 1
}

valid_git_sha() {
    local sha="$1"
    local len="${#sha}"
    if [ "${len}" -lt 12 ] || [ "${len}" -gt 64 ]; then
        return 1
    fi
    local pat='^[0-9a-fA-F]+$'
    if printf '%s' "${sha}" | grep -Eq "${pat}"; then
        return 0
    fi
    return 1
}

hash_manifest_entry() {
    local item_dir="$1"
    local rel="$2"
    local full="${item_dir}/${rel}"
    if [ -L "${full}" ] || [ ! -f "${full}" ]; then
        err "symlink or non-file refused: ${full}"
        return 1
    fi
    local digest
    digest="$(sha256sum "${full}" | awk '{print $1}')"
    printf '%s\0%s\n' "${rel}" "${digest}"
}

compute_bundle_sha256() {
    local item_dir="$1"
    validate_safe_path "${item_dir}" || return 1
    if [ -L "${item_dir}" ] || [ ! -d "${item_dir}" ]; then
        err "invalid item directory: ${item_dir}"
        return 1
    fi
    local bundle_dir="${item_dir}/bundle"
    if [ -L "${bundle_dir}" ] || [ ! -d "${bundle_dir}" ]; then
        err "missing bundle directory: ${bundle_dir}"
        return 1
    fi

    local symlinks
    symlinks="$(find "${bundle_dir}" -type l -print)"
    if [ "${#symlinks}" -gt 0 ]; then
        err "symlink refused inside ${bundle_dir}"
        return 1
    fi

    local prefix_sed="s|^${item_dir}/||"
    local rel_list
    rel_list="$(find "${bundle_dir}" -type f -print | sed "${prefix_sed}" | LC_ALL=C sort)"
    if [ "${#rel_list}" -eq 0 ]; then
        err "anti-vacuity failure: empty bundle in ${item_dir}"
        return 1
    fi

    if [ -L "${item_dir}/poster.png" ] || [ -L "${item_dir}/poster.svg" ]; then
        err "symlink poster refused in ${item_dir}"
        return 1
    fi
    if [ -f "${item_dir}/poster.png" ]; then
        rel_list="$(printf '%s\nposter.png\n' "${rel_list}" | LC_ALL=C sort)"
    fi
    if [ -f "${item_dir}/poster.svg" ]; then
        rel_list="$(printf '%s\nposter.svg\n' "${rel_list}" | LC_ALL=C sort)"
    fi

    local manifest_tmp
    manifest_tmp="$(mktemp)"
    local rel=''
    while IFS= read -r rel; do
        [ -z "${rel}" ] && continue
        if ! hash_manifest_entry "${item_dir}" "${rel}" >> "${manifest_tmp}"; then
            rm -f -- "${manifest_tmp}"
            return 1
        fi
    done <<< "${rel_list}"

    local final_sha
    final_sha="$(sha256sum "${manifest_tmp}" | awk '{print $1}')"
    rm -f -- "${manifest_tmp}"
    printf '%s\n' "${final_sha}"
}

write_poster_svg() {
    local dst="$1"
    local kind="$2"
    local slug="$3"
    local title="$4"
    printf "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 320 180\" width=\"320\" height=\"180\"><rect width=\"320\" height=\"180\" fill=\"#0d1117\"/><rect x=\"12\" y=\"12\" width=\"296\" height=\"156\" rx=\"8\" fill=\"#161b22\" stroke=\"#30363d\"/><text x=\"24\" y=\"44\" fill=\"#58a6ff\" font-family=\"monospace\" font-size=\"12\">%s // %s</text><text x=\"24\" y=\"84\" fill=\"#e6edf3\" font-family=\"sans-serif\" font-size=\"14\">%s</text><text x=\"24\" y=\"148\" fill=\"#3fb950\" font-family=\"monospace\" font-size=\"11\">board-receipt-v1 | relative ./ stage</text></svg>\n" \
        "${kind}" "${slug}" "${title}" > "${dst}"
}

write_minimal_termtape() {
    local dst="$1"
    # Valid deterministic TRMT\x01 v1 header (43 B) + 1 Line frame (14 B):
    # magic="TRMT\x01", cols=80 (0x50), rows=22 (0x16), loop_pause_ms=1500 (0xdc 0x05),
    # 32 zero sha256 bytes, frame_count=1 (0x01 0x00),
    # frame: at_ms=0 (4B), op=1 (Line), style=2 (Ok), typing_ms=0 (2B), text_len=4 (0x04 0x00), "PASS".
    printf 'TRMT\001\120\026\334\005' > "${dst}"
    printf '\000\000\000\000\000\000\000\000\000\000\000\000\000\000\000\000' >> "${dst}"
    printf '\000\000\000\000\000\000\000\000\000\000\000\000\000\000\000\000' >> "${dst}"
    printf '\001\000\000\000\000\000\001\002\000\000\004\000PASS' >> "${dst}"
}

build_facts_json() {
    if [ -n "${BOARD_FACTS_JSON}" ]; then
        printf '%s' "${BOARD_FACTS_JSON}" | tr -d '\r\n'
        return 0
    fi
    local q='"'
    printf '{%sshacl_conforms%s:%s,%scoverage_pct%s:%s,%sprobar_e2e_pass%s:%s,%slayout_audit_defects%s:%s,%sboot_ms%s:%s,%sframe_p50_ms%s:%s,%sframe_p95_ms%s:%s,%smutation_killed%s:%s,%smutation_total%s:%s}' \
        "${q}" "${q}" "${BOARD_SHACL_CONFORMS}" \
        "${q}" "${q}" "${BOARD_COVERAGE_PCT}" \
        "${q}" "${q}" "${BOARD_PROBAR_E2E_PASS}" \
        "${q}" "${q}" "${BOARD_LAYOUT_DEFECTS}" \
        "${q}" "${q}" "${BOARD_BOOT_MS}" \
        "${q}" "${q}" "${BOARD_FRAME_P50_MS}" \
        "${q}" "${q}" "${BOARD_FRAME_P95_MS}" \
        "${q}" "${q}" "${BOARD_MUTATION_KILLED}" \
        "${q}" "${q}" "${BOARD_MUTATION_TOTAL}"
}

write_stage_html() {
    local dst="$1"
    local kind="$2"
    local slug="$3"
    local title="$4"
    local boot_js="$5"
    local preset="$6"
    if [ "${kind}" = "term" ]; then
        printf "<!doctype html>\n<html lang=\"en\"><head><meta charset=\"utf-8\"><meta name=\"viewport\" content=\"width=device-width,initial-scale=1\"><title>%s (%s)</title><style>body{margin:0;background:#0d1117;color:#e6edf3;font-family:monospace;padding:16px}canvas{display:block;max-width:100%%;border:1px solid #30363d;border-radius:6px}[data-sim-poster][hidden]{display:none}</style></head><body><main data-sim-root data-sim-kind=\"%s\" data-sim-slug=\"%s\" data-term-tape-url=\"./tape.termtape\"><h1>%s</h1><div data-sim-poster><img src=\"../poster.svg\" alt=\"%s poster\" width=\"320\" height=\"180\"></div><canvas data-sim-canvas width=\"640\" height=\"360\"></canvas><p data-sim-readout>ready</p><p data-sim-metric>boot=0ms</p></main><script type=\"module\" src=\"./%s\"></script></body></html>\n" \
            "${title}" "${kind}" "${kind}" "${slug}" "${title}" "${title}" "${boot_js}" > "${dst}"
    else
        printf "<!doctype html>\n<html lang=\"en\"><head><meta charset=\"utf-8\"><meta name=\"viewport\" content=\"width=device-width,initial-scale=1\"><title>%s (%s)</title><style>body{margin:0;background:#0d1117;color:#e6edf3;font-family:monospace;padding:16px}canvas{display:block;max-width:100%%;border:1px solid #30363d;border-radius:6px}[data-sim-poster][hidden]{display:none}</style></head><body><main data-sim-root data-sim-kind=\"%s\" data-sim-slug=\"%s\" data-sim-preset=\"%s\"><h1>%s</h1><div data-sim-poster><img src=\"../poster.svg\" alt=\"%s poster\" width=\"320\" height=\"180\"></div><canvas data-sim-canvas data-sim-preset=\"%s\" width=\"640\" height=\"360\"></canvas><p data-sim-readout>ready</p></main><script type=\"module\" src=\"./%s\"></script></body></html>\n" \
            "${title}" "${kind}" "${kind}" "${slug}" "${preset}" "${title}" "${title}" "${preset}" "${boot_js}" > "${dst}"
    fi
}

emit_board_item() {
    local board_root="$1"
    local kind="$2"
    local slug="$3"
    local title="$4"
    local vendor_pack="$5"
    local git_sha="$6"
    local preset="${7:-}"

    valid_slug "${slug}" || die "invalid slug: ${slug}"
    valid_git_sha "${git_sha}" || die "invalid git_sha: ${git_sha}"

    local tarball="${REPO_ROOT}/site/vendor/${vendor_pack}/bundle.tar.gz"
    if [ ! -f "${tarball}" ]; then
        die "missing vendor tarball: ${tarball}"
    fi

    local item_dir="${board_root}/${kind}/${slug}"
    validate_safe_path "${item_dir}" || exit 1
    local bundle_dir="${item_dir}/bundle"
    rm -rf -- "${item_dir:?}" # bashrs disable-line=SEC010
    mkdir -p "${bundle_dir}" # bashrs disable-line=SEC010

    tar -xzf "${tarball}" -C "${bundle_dir}" # bashrs disable-line=SEC010
    local boot_js="${vendor_pack}_boot.js"
    local boot_path="${bundle_dir}/${boot_js}"
    if [ ! -f "${boot_path}" ]; then
        die "expected boot script ${boot_js} missing from ${tarball}"
    fi

    if [ "${kind}" = "term" ]; then
        local built_tape="${REPO_ROOT}/site/public/terminals/${slug}/tape.termtape"
        validate_safe_path "${built_tape}" || exit 1
        if [ -s "${built_tape}" ]; then
            cat "${built_tape}" > "${bundle_dir}/tape.termtape"
        else
            write_minimal_termtape "${bundle_dir}/tape.termtape"
        fi
    fi

    write_stage_html "${bundle_dir}/index.html" "${kind}" "${slug}" "${title}" "${boot_js}" "${preset}"
    write_poster_svg "${item_dir}/poster.svg" "${kind}" "${slug}" "${title}"

    local bundle_sha
    bundle_sha="$(compute_bundle_sha256 "${item_dir}")" || die "failed bundle_sha256 for ${kind}/${slug}"

    local facts_compact
    facts_compact="$(build_facts_json)"
    local facts_sha
    facts_sha="$(printf '%s' "${facts_compact}" | sha256sum | awk '{print $1}')"

    printf "{\n  \"schema\": \"board-receipt-v1\",\n  \"kind\": \"%s\",\n  \"slug\": \"%s\",\n  \"git_sha\": \"%s\",\n  \"bundle_sha256\": \"%s\",\n  \"facts_sha256\": \"%s\",\n  \"facts\": %s\n}\n" \
        "${kind}" "${slug}" "${git_sha}" "${bundle_sha}" "${facts_sha}" "${facts_compact}" > "${item_dir}/receipt.json"
}

extract_json_str() {
    local file="$1"
    local key="$2"
    local awk_prog
    awk_prog='$0 ~ pat { s = $0; sub(pre, "", s); sub(/".*/, "", s); print s; exit }'
    awk -v pat="\"${key}\":" -v pre=".*\"${key}\":[[:space:]]*\"" "${awk_prog}" "${file}"
}

verify_receipt_json() {
    local receipt_path="$1"
    validate_safe_path "${receipt_path}" || return 1
    if [ -L "${receipt_path}" ] || [ ! -s "${receipt_path}" ]; then
        err "missing or symlinked receipt: ${receipt_path}"
        return 1
    fi
    local item_dir
    item_dir="$(dirname "${receipt_path}")"
    local expected_slug
    expected_slug="$(basename "${item_dir}")"
    local expected_kind
    expected_kind="$(basename "$(dirname "${item_dir}")")"

    local schema
    schema="$(extract_json_str "${receipt_path}" 'schema')"
    if [ "${schema}" != "board-receipt-v1" ]; then
        err "bad schema in ${receipt_path}: ${schema}"
        return 1
    fi

    local kind
    kind="$(extract_json_str "${receipt_path}" 'kind')"
    local slug
    slug="$(extract_json_str "${receipt_path}" 'slug')"
    if [ "${kind}" != "${expected_kind}" ] || [ "${slug}" != "${expected_slug}" ]; then
        err "kind/slug mismatch in ${receipt_path}: ${kind}/${slug} != ${expected_kind}/${expected_slug}"
        return 1
    fi
    if ! valid_slug "${slug}"; then
        err "invalid slug ${slug}"
        return 1
    fi

    local git_sha
    git_sha="$(extract_json_str "${receipt_path}" 'git_sha')"
    if ! valid_git_sha "${git_sha}"; then
        err "invalid git_sha in ${receipt_path}: ${git_sha}"
        return 1
    fi

    local recorded_bundle_sha
    recorded_bundle_sha="$(extract_json_str "${receipt_path}" 'bundle_sha256')"
    local live_bundle_sha
    live_bundle_sha="$(compute_bundle_sha256 "${item_dir}")" || return 1
    if [ "${recorded_bundle_sha}" != "${live_bundle_sha}" ]; then
        err "bundle_sha256 drift in ${receipt_path}: recorded=${recorded_bundle_sha} live=${live_bundle_sha}"
        return 1
    fi

    local recorded_facts_sha
    recorded_facts_sha="$(extract_json_str "${receipt_path}" 'facts_sha256')"
    local facts_line
    facts_line="$(awk '/"facts":/{s=$0;sub(/.*"facts":[[:space:]]*/,"",s);sub(/[[:space:]]*$/,"",s);print s;exit}' "${receipt_path}")"
    local live_facts_sha
    live_facts_sha="$(printf '%s' "${facts_line}" | sha256sum | awk '{print $1}')"
    if [ "${recorded_facts_sha}" != "${live_facts_sha}" ]; then
        err "facts_sha256 mismatch in ${receipt_path}: recorded=${recorded_facts_sha} live=${live_facts_sha}"
        return 1
    fi

    return 0
}

verify_board_root() {
    local board_root="$1"
    validate_safe_path "${board_root}" || return 1
    if [ ! -d "${board_root}" ]; then
        err "missing board root: ${board_root}"
        return 1
    fi

    local receipts
    receipts="$(find "${board_root}" -mindepth 3 -maxdepth 3 -name receipt.json | LC_ALL=C sort)"
    if [ "${#receipts}" -eq 0 ]; then
        err "anti-vacuity failure: 0 receipts found under ${board_root}"
        return 1
    fi

    local count=0
    local rp=''
    while IFS= read -r rp; do
        [ -z "${rp}" ] && continue
        verify_receipt_json "${rp}" || return 1
        count=$((count + 1))
    done <<< "${receipts}"

    if [ "${count}" -eq 0 ]; then
        err "anti-vacuity failure: 0 verified receipts under ${board_root}"
        return 1
    fi
    printf 'export-preview-board: verified %s receipts under %s\n' "${count}" "${board_root}"
    return 0
}

export_all() {
    local board_root="$1"
    validate_safe_path "${board_root}" || exit 1
    mkdir -p "${board_root}" # bashrs disable-line=SEC010

    local git_sha
    git_sha="$(git -C "${REPO_ROOT}" rev-parse HEAD)"
    valid_git_sha "${git_sha}" || die "git rev-parse HEAD returned invalid sha: ${git_sha}"

    local toml_file="${REPO_ROOT}/site/content/terminals/sovereign-cli.toml"
    if [ ! -s "${toml_file}" ]; then
        die "missing terminal transcript file: ${toml_file}"
    fi

    local awk_terms='/^slug = "/{s=$0;sub(/^slug = "/,"",s);sub(/"$/,"",s);sl=s;next} /^title = "/{t=$0;sub(/^title = "/,"",t);sub(/"$/,"",t);if(sl!=""){print sl "\t" t;sl=""}}'
    local term_rows
    term_rows="$(awk "${awk_terms}" "${toml_file}")"
    if [ "${#term_rows}" -eq 0 ]; then
        die "anti-vacuity failure: 0 terminal slugs in ${toml_file}"
    fi

    local slug=''
    local title=''
    while IFS=$'\t' read -r slug title; do
        [ -z "${slug}" ] && continue
        emit_board_item "${board_root}" "term" "${slug}" "${title}" "termsim" "${git_sha}"
    done <<< "${term_rows}"

    emit_board_item "${board_root}" "sim" "rocket-ascent-3d" "Rocket Ascent 3D" "aero" "${git_sha}" "rocket_ascent_3d"
    emit_board_item "${board_root}" "game" "games2d-arena" "2D WASM Game Arena" "games2d" "${git_sha}" "pong"

    verify_board_root "${board_root}" || die "exported board failed verification"
}

self_test() {
    local work
    work="$(mktemp -d)"
    TMP_WORK="${work}"

    # 1. Anti-vacuity: empty directory MUST fail
    mkdir -p "${work}/empty" # bashrs disable-line=SEC010
    if ! must_fail verify_board_root "${work}/empty"; then
        die "self-test failed: empty board root accepted"
    fi

    # 2. Valid exported item MUST pass (and emit real termtape + data-term-tape-url + preset)
    emit_board_item "${work}/board" "term" "apr-sim-verify" "Aprender CLI Check" "termsim" "abcdef1234567890abcdef1234567890abcdef12"
    emit_board_item "${work}/board" "sim" "rocket-ascent-3d" "Rocket Ascent 3D" "aero" "abcdef1234567890abcdef1234567890abcdef12" "rocket_ascent_3d"
    verify_board_root "${work}/board" >/dev/null || die "self-test failed: valid board item rejected"
    if [ ! -s "${work}/board/term/apr-sim-verify/bundle/tape.termtape" ]; then
        die "self-test failed: missing tape.termtape in term bundle"
    fi
    if ! grep -Fq 'data-term-tape-url="./tape.termtape"' "${work}/board/term/apr-sim-verify/bundle/index.html"; then
        die "self-test failed: missing data-term-tape-url in term stage HTML"
    fi
    if ! grep -Fq 'data-sim-preset="rocket_ascent_3d"' "${work}/board/sim/rocket-ascent-3d/bundle/index.html"; then
        die "self-test failed: missing data-sim-preset in sim stage HTML"
    fi

    # 3. Tampered bundle file MUST fail bundle_sha256 check
    cp -r "${work}/board" "${work}/board-tamper-bundle"
    printf 'tampered\n' >> "${work}/board-tamper-bundle/term/apr-sim-verify/bundle/index.html"
    if ! must_fail verify_board_root "${work}/board-tamper-bundle"; then
        die "self-test failed: tampered bundle accepted"
    fi

    # 4. Non-hex git_sha MUST fail
    cp -r "${work}/board" "${work}/board-bad-sha"
    sed -i 's/"git_sha": "[^"]*"/"git_sha": "zzzzzzzzzzzzzzzz"/' "${work}/board-bad-sha/term/apr-sim-verify/receipt.json"
    if ! must_fail verify_board_root "${work}/board-bad-sha"; then
        die "self-test failed: non-hex git_sha accepted"
    fi

    # 5. Tampered facts_sha256 MUST fail
    cp -r "${work}/board" "${work}/board-bad-facts"
    sed -i 's/"facts_sha256": "[^"]*"/"facts_sha256": "0000000000000000000000000000000000000000000000000000000000000000"/' "${work}/board-bad-facts/term/apr-sim-verify/receipt.json"
    if ! must_fail verify_board_root "${work}/board-bad-facts"; then
        die "self-test failed: tampered facts_sha256 accepted"
    fi

    rm -rf -- "${work:?}"
    TMP_WORK=''
    printf 'export-preview-board: self-test PASS (5/5 assertions)\n'
}

main() {
    case "${1:-}" in
        --self-test)
            self_test
            ;;
        --verify)
            verify_board_root "${2:-${DEFAULT_OUT}}" || exit 1
            ;;
        --verify-receipt)
            verify_receipt_json "${2:?missing receipt.json path}" || exit 1
            ;;
        --out)
            export_all "${2:?missing output directory}"
            ;;
        "")
            export_all "${DEFAULT_OUT}"
            ;;
        *)
            die "usage: $0 [--self-test | --verify <dir> | --verify-receipt <file> | --out <dir>]"
            ;;
    esac
}

main "$@"
