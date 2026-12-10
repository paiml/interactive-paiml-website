#!/usr/bin/env bash
# deploy.sh -- Non-destructive production cutover for interactive.paiml.com.
# Snapshots S3 -> syncs site/public WITHOUT --delete -> uploads service-worker unregister -> invalidates CloudFront.
set -euo pipefail

BUCKET="${S3_BUCKET:-interactive.paiml.com-production-mces4cme}"
REGION="${AWS_REGION:-us-east-1}"
DIST_ID="${CF_DIST_ID:-ELY820FVFXAFF}"
LIVE_URL="${LIVE_URL:-https://interactive.paiml.com}"
# NOT done by this script (SITE-AUDIT-001 A-04 and A-06): the CloudFront response-headers policy for
# distribution ELY820FVFXAFF. The target is to drop `X-Frame-Options: DENY`, send a `frame-ancestors`
# allow-list header so `?embed=1` pages render inside allowed iframes, and compress and cache `/`.
# Nothing here applies or checks that policy. Pages must not set framing rules in a meta tag
# (site-gates checks that), because the response header is the only place browsers honour them.
POSTER_CATEGORIES="models simulations solutions cheatsheets math games terminals maps finance notebooks"
SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
ROOT_DIR="$(dirname "${SCRIPT_DIR}")"
PUBLIC_DIR="${ROOT_DIR}/site/public"
E2E_MANIFEST="${ROOT_DIR}/site/e2e/Cargo.toml"
PLAYBOOK_FILE="${ROOT_DIR}/playbooks/site-e2e.yaml"
DRY_RUN=0
TMP_WORK=''
TMP_WASM_STAGE=''
# Stage timing (RM-08): TIMING_T0 is set when deploy_site starts; T_* are seconds since it, set at each stage end.
TIMING_T0=''
TIMING_DONE=0
T_PRE=0
T_SNAP=0
T_UPLOAD=0
T_INV=0
T_POST=0

cleanup() {
    # The timing line prints on success from deploy_site and on failure here (once).
    print_timing
    if [ -n "${TMP_WASM_STAGE}" ] && [ -e "${TMP_WASM_STAGE}" ]; then
        rm -rf -- "${TMP_WASM_STAGE:?}"
    fi
    if [ -n "${TMP_WORK}" ] && [ -e "${TMP_WORK}" ]; then
        rm -rf -- "${TMP_WORK:?}"
    fi
}
trap cleanup EXIT

err() {
    printf 'deploy: %s\n' "$1" >&2
    return 1
}

die() {
    err "$1" || true
    exit 1
}

validate_safe_path() {
    case "$1" in
        *..*) printf 'deploy: unsafe traversal sequence in path: %s\n' "$1" >&2; return 1 ;;
    esac
    return 0
}

must_fail() {
    if "$@" >/dev/null 2>&1; then
        return 1
    fi
    return 0
}

run_cmd() {
    if [ "${DRY_RUN}" -eq 1 ]; then
        printf '[dry-run] %s\n' "$*"
    else
        "$@"
    fi
}

s3_cp() {
    local src="$1"
    local dst="$2"
    local ctype="$3"
    local cctrl="$4"
    run_cmd aws s3 cp "${src}" "${dst}" --region "${REGION}" --content-type "${ctype}" --cache-control "${cctrl}" # bashrs disable-line=SEC010,SEC014
}

validate_pack_name() {
    local pack="$1"
    case "${pack}" in
        ""|*..*|*/*|*[!a-z0-9_-]*|-*|_* )
            err "invalid active pack name: ${pack}"
            return 1
            ;;
        *)
            return 0
            ;;
    esac
}

require_glob() {
    local dir="$1"
    validate_safe_path "${dir}" || return 1
    local target_path="${dir}/$2"
    local found
    found="$(find "${dir}" -maxdepth 3 -type f -size +0c -path "${target_path}" | wc -l | tr -d ' ')"
    if [ "${found}" -lt 1 ]; then
        err "missing or empty required asset matching $2 in ${dir}"
        return 1
    fi
}

detect_wasm_encoding() {
    if command -v brotli >/dev/null 2>&1; then
        printf 'br\n'
    elif command -v gzip >/dev/null 2>&1; then
        printf 'gzip\n'
    else
        err "neither brotli nor gzip found on PATH for .wasm wire compression"
        return 1
    fi
}

stage_compressed_wasm() {
    local src_dir="$1"
    local stage_dir="$2"
    local encoding="$3"
    validate_safe_path "${src_dir}" || return 1
    validate_safe_path "${stage_dir}" || return 1
    if [ ! -s "${src_dir}/.active-bundles" ]; then
        err "missing or empty .active-bundles in ${src_dir}"
        return 1
    fi
    local staged=0
    local pack=''
    local prefix=''
    local wasm=''
    local base=''
    local dst=''
    while IFS= read -r pack || [ -n "${pack}" ]; do
        if [ -z "${pack}" ]; then
            continue
        fi
        validate_pack_name "${pack}" || return 1
        prefix="${pack//-/_}"
        mkdir -p "${stage_dir}/${pack}" # bashrs disable-line=SEC010
        for wasm in "${src_dir}/${pack}/${prefix}_web_bg."*.wasm; do
            if [ ! -s "${wasm}" ]; then
                err "missing or empty active wasm bundle for pack '${pack}'"
                return 1
            fi
            base="${wasm##*/}"
            dst="${stage_dir}/${pack}/${base}"
            if [ "${encoding}" = "br" ]; then
                brotli -q 11 -c "${wasm}" > "${dst}" || return 1
            elif [ "${encoding}" = "gzip" ]; then
                gzip -9 -c "${wasm}" > "${dst}" || return 1
            else
                err "unsupported wasm encoding '${encoding}'"
                return 1
            fi
            if [ ! -s "${dst}" ]; then
                err "compressed wasm output empty: ${dst}"
                return 1
            fi
            staged=$((staged+1))
        done
    done < "${src_dir}/.active-bundles"
    if [ "${staged}" -lt 1 ]; then
        err "anti-vacuity refusal: staged 0 compressed .wasm files from ${src_dir}"
        return 1
    fi
}

first_staged_wasm_key() {
    local stage_dir="$1"
    local f=''
    for f in "${stage_dir}"/*/*.wasm; do
        if [ -s "${f}" ]; then
            printf '%s\n' "${f#"${stage_dir}"/}"
            return 0
        fi
    done
    err "no staged .wasm found in ${stage_dir}"
    return 1
}

# $1 is the `[ContentType,ContentEncoding]` text output of `aws s3api head-object`, tab separated.
validate_wasm_object_headers() {
    local head="$1"
    local encoding="$2"
    local tab=''
    tab="$(printf '\t')"
    local ctype="${head%%"${tab}"*}"
    local cenc="${head#*"${tab}"}"
    if [ "${ctype}" != "application/wasm" ]; then
        err "uploaded .wasm has Content-Type '${ctype}', expected application/wasm"
        return 1
    fi
    if [ "${cenc}" != "${encoding}" ]; then
        err "uploaded .wasm has Content-Encoding '${cenc}', expected '${encoding}'"
        return 1
    fi
    return 0
}

probe_wasm_object_headers() {
    local key="$1"
    local encoding="$2"
    if [ "${DRY_RUN}" -eq 1 ]; then
        printf '[dry-run] probe_wasm_object_headers s3://%s/%s expects application/wasm %s\n' "${BUCKET}" "${key}" "${encoding}"
        return 0
    fi
    local head=''
    if ! head="$(aws s3api head-object --bucket "${BUCKET}" --key "${key}" --region "${REGION}" --query '[ContentType,ContentEncoding]' --output text)"; then
        err "head-object failed for s3://${BUCKET}/${key}"
        return 1
    fi
    validate_wasm_object_headers "${head}" "${encoding}"
}

validate_public_dir() {
    local dir="$1"
    if [ ! -d "${dir}" ]; then
        err "missing build directory: ${dir}"
        return 1
    fi
    local req
    for req in index.html sitemap.xml marketing-feed.json api/v1/catalog.json api/v1/surfaces.json api/v1/sim-index.json api/v1/build.json robots.txt site.css favicon.svg img/paiml-logo.svg posters/site-og.png .active-bundles; do
        if [ ! -s "${dir}/${req}" ]; then
            err "missing or empty required file: ${dir}/${req}"
            return 1
        fi
    done
    local pcat=''
    for pcat in ${POSTER_CATEGORIES}; do
        require_glob "${dir}" "posters/${pcat}/*.png" || return 1
    done
    local active_count=0
    local seen_packs=' '
    local pack=''
    local prefix=''
    while IFS= read -r pack || [ -n "${pack}" ]; do
        if [ -z "${pack}" ]; then
            continue
        fi
        validate_pack_name "${pack}" || return 1
        case "${seen_packs}" in
            *" ${pack} "*)
                err "duplicate active pack '${pack}' in .active-bundles"
                return 1
                ;;
            *)
                seen_packs="${seen_packs}${pack} "
                ;;
        esac
        prefix="${pack//-/_}"
        require_glob "${dir}" "${pack}/${prefix}_boot.*.js" || return 1
        require_glob "${dir}" "${pack}/${prefix}_web.*.js" || return 1
        require_glob "${dir}" "${pack}/${prefix}_web_bg.*.wasm" || return 1
        active_count=$((active_count+1))
    done < "${dir}/.active-bundles"
    if [ "${active_count}" -lt 1 ]; then
        err "empty .active-bundles manifest in ${dir}"
        return 1
    fi

    require_glob "${dir}" "apr/*.apr" || return 1
    require_glob "${dir}" "games-apr/*.apr" || return 1
    local html_count
    html_count="$(find "${dir}" -name '*.html' | wc -l | tr -d ' ')"
    if [ "${html_count}" -lt 100 ]; then
        err "anti-vacuity refusal: found ${html_count} HTML files in ${dir}, expected >= 100"
        return 1
    fi
}

# Usage: run_e2e_tests MANIFEST PUBLIC_DIR BASE_URL [cargo test args...]
# Runs from the crate directory because some build environments refuse `cargo test --manifest-path`.
# An empty BASE_URL audits PUBLIC_DIR locally, whatever the caller's environment says.
run_e2e_tests() {
    local crate_dir
    crate_dir="$(dirname "$1")"
    local public_dir="$2"
    local base_url="$3"
    shift 3
    validate_safe_path "${crate_dir}" || return 1
    (
        cd "${crate_dir}" || exit 1 # bashrs disable-line=SEC010
        export LAYOUT_AUDIT_PUBLIC_DIR="${public_dir}"
        export LAYOUT_AUDIT_BASE_URL="${base_url}"
        run_cmd cargo test --locked "$@"
    )
}

# Gate functions return explicitly on every failed step: errexit is off inside a
# function whenever its caller uses `if`, `||` or `&&`.
run_pre_deploy_layout_gate() {
    local dir="$1"
    local manifest="${2:-${E2E_MANIFEST}}"
    local playbook="${3:-${PLAYBOOK_FILE}}"
    validate_safe_path "${dir}" || return 1
    validate_safe_path "${manifest}" || return 1
    validate_safe_path "${playbook}" || return 1
    if [ ! -d "${dir}" ]; then
        err "pre-deploy gate refused: missing public dir ${dir}"
        return 1
    fi
    local route_count
    route_count="$(find "${dir}" -name 'index.html' | wc -l | tr -d ' ')"
    if [ "${route_count}" -lt 1 ]; then
        err "pre-deploy gate refused: anti-vacuity found 0 index.html routes in ${dir}"
        return 1
    fi
    if [ ! -f "${manifest}" ]; then
        err "pre-deploy gate refused: missing E2E manifest ${manifest}"
        return 1
    fi
    if [ ! -f "${playbook}" ]; then
        err "pre-deploy gate refused: missing probar playbook ${playbook}"
        return 1
    fi
    if [ "${DRY_RUN}" -eq 0 ]; then
        if ! command -v probador >/dev/null 2>&1; then
            err "pre-deploy gate refused: probador not found on PATH"
            return 1
        fi
        if ! command -v cargo >/dev/null 2>&1; then
            err "pre-deploy gate refused: cargo not found on PATH"
            return 1
        fi
    fi
    run_cmd probador playbook "${playbook}" --fail-fast --mutate -o "${ROOT_DIR}/target/probar/playbooks" || return 1
    run_e2e_tests "${manifest}" "${dir}" '' || return 1
}

validate_styled_404_response() {
    local http_code="$1"
    local ctype="$2"
    local body_file="$3"
    if [ "${http_code}" != "404" ]; then
        err "post-deploy 404 probe failed: expected HTTP 404, got ${http_code}"
        return 1
    fi
    case "${ctype}" in
        *text/html*) ;;
        *)
            err "post-deploy 404 probe failed: expected text/html Content-Type, got '${ctype}'"
            return 1
            ;;
    esac
    if grep -qE 'NoSuchKey|application/xml' "${body_file}"; then
        err "post-deploy 404 probe failed: raw S3 XML error detected in 404 body"
        return 1
    fi
    return 0
}

probe_styled_404() {
    local url="$1"
    local probe_url="${url%/}/does-not-exist-deploy-probe"
    if [ "${DRY_RUN}" -eq 1 ]; then
        printf '[dry-run] probe_styled_404 %s\n' "${probe_url}"
        return 0
    fi
    local body_file
    body_file="$(mktemp)"
    TMP_WORK="${body_file}"
    local meta=''
    if ! meta="$(curl -sS -o "${body_file}" -w '%{http_code}|%{content_type}' "${probe_url}")"; then
        rm -f -- "${body_file}"
        TMP_WORK=''
        err "post-deploy 404 probe curl failed for ${probe_url}"
        return 1
    fi
    local http_code="${meta%%|*}"
    local ctype="${meta#*|}"
    local rc=0
    validate_styled_404_response "${http_code}" "${ctype}" "${body_file}" || rc=$?
    rm -f -- "${body_file}"
    TMP_WORK=''
    return "${rc}"
}

run_post_deploy_layout_gate() {
    local dir="$1"
    local url="${2:-${LIVE_URL}}"
    local manifest="${3:-${E2E_MANIFEST}}"
    validate_safe_path "${dir}" || return 1
    validate_safe_path "${manifest}" || return 1
    case "${url}" in
        https://*|http://*) ;;
        *)
            err "post-deploy gate refused: invalid LIVE_URL ${url}"
            return 1
            ;;
    esac
    if [ ! -f "${manifest}" ]; then
        err "post-deploy gate refused: missing E2E manifest ${manifest}"
        return 1
    fi
    if [ "${DRY_RUN}" -eq 0 ]; then
        if ! command -v curl >/dev/null 2>&1; then
            err "post-deploy gate refused: curl not found on PATH"
            return 1
        fi
        if ! command -v cargo >/dev/null 2>&1; then
            err "post-deploy gate refused: cargo not found on PATH"
            return 1
        fi
    fi
    run_cmd curl -fsSI "${url}/" || return 1
    probe_styled_404 "${url}" || return 1
    run_e2e_tests "${manifest}" "${dir}" "${url}" --test layout_audit || return 1
}

deploy_site() {
    local dir="$1"
    TIMING_T0="${SECONDS}"
    T_PRE=0
    T_SNAP=0
    T_UPLOAD=0
    T_INV=0
    T_POST=0
    TIMING_DONE=0
    validate_safe_path "${dir}"
    validate_safe_path "${BUCKET}"
    # Both gates are plain calls so errexit stays on inside them; never append `|| ...`.
    validate_public_dir "${dir}"
    # 0. Mandatory pre-deploy probar + 100%-route LayoutAudit gate (no bypass flag)
    run_pre_deploy_layout_gate "${dir}"
    if [ "${DRY_RUN}" -eq 0 ] && ! command -v aws >/dev/null 2>&1; then
        die "aws CLI not found on PATH"
    fi
    # The read-back needs jq: refuse before anything is published, not after the cutover.
    if [ "${DRY_RUN}" -eq 0 ] && ! command -v jq >/dev/null 2>&1; then
        die "jq not found on PATH"
    fi

    local -a js_includes=(--exclude "*")
    local -a wasm_includes=(--exclude "*")
    local pack=''
    local prefix=''
    while IFS= read -r pack || [ -n "${pack}" ]; do
        if [ -z "${pack}" ]; then
            continue
        fi
        validate_pack_name "${pack}" || exit 1
        prefix="${pack//-/_}"
        js_includes+=(--include "${pack}/${prefix}_*.js")
        wasm_includes+=(--include "${pack}/${prefix}_*.wasm")
    done < "${dir}/.active-bundles"
    js_includes+=(--exclude ".active-bundles" --exclude "*/.active-bundles")
    wasm_includes+=(--exclude ".active-bundles" --exclude "*/.active-bundles")

    local stamp="${SOURCE_DATE_EPOCH:-}"
    if [ -z "${stamp}" ]; then
        stamp="$(date -u +%Y%m%dT%H%M%SZ)" # bashrs disable-line=DET002
    fi
    local backup_prefix="s3://${BUCKET}/_backups/pre-cutover-${stamp}/"

    # Compress the active .wasm bundles BEFORE anything is published, so a failure here (no
    # compressor, an empty bundle) leaves the live site untouched (A-05).
    local wasm_encoding=''
    wasm_encoding="$(detect_wasm_encoding)"
    printf 'deploy: .wasm wire encoding: %s\n' "${wasm_encoding}" >&2
    local wasm_stage=''
    wasm_stage="$(mktemp -d)"
    TMP_WASM_STAGE="${wasm_stage}"
    stage_compressed_wasm "${dir}" "${wasm_stage}" "${wasm_encoding}"
    local wasm_probe_key=''
    wasm_probe_key="$(first_staged_wasm_key "${wasm_stage}")"
    phase_done 1

    # 1. Pre-cutover snapshot (excludes _backups/ to prevent recursion)
    run_cmd aws s3 sync "s3://${BUCKET}/" "${backup_prefix}" \
        --region "${REGION}" \
        --exclude "_backups/*"
    phase_done 2

    # 2. Non-destructive upload WITHOUT --delete (never uploads .active-bundles).
    # Order is load-bearing (RM-06): immutable hash-named bundles and posters first, then the
    # stylesheet, JSON and sitemap, and *.html last, so no live page points at a missing bundle.

    # Upload the pre-compressed active .wasm bundles staged above (A-05).
    run_cmd aws s3 sync "${wasm_stage}/" "s3://${BUCKET}/" \
        --region "${REGION}" \
        "${wasm_includes[@]}" \
        --content-type "application/wasm" \
        --content-encoding "${wasm_encoding}" \
        --cache-control "public, max-age=31536000, immutable"
    rm -rf -- "${wasm_stage:?}"
    TMP_WASM_STAGE=''
    # Read one uploaded object back: a compressed body stored without its encoding breaks every page.
    probe_wasm_object_headers "${wasm_probe_key}" "${wasm_encoding}"

    run_cmd aws s3 sync "${dir}/" "s3://${BUCKET}/" \
        --region "${REGION}" \
        "${js_includes[@]}" \
        --content-type "text/javascript" \
        --cache-control "public, max-age=31536000, immutable"

    run_cmd aws s3 sync "${dir}/" "s3://${BUCKET}/" \
        --region "${REGION}" \
        --exclude "*" \
        --include "apr/*.apr" \
        --include "games-apr/*.apr" \
        --exclude ".active-bundles" \
        --content-type "application/octet-stream" \
        --cache-control "public, max-age=86400"

    run_cmd aws s3 sync "${dir}/" "s3://${BUCKET}/" \
        --region "${REGION}" \
        --exclude "*" \
        --include "favicon.svg" \
        --include "img/*.svg" \
        --include "posters/*.svg" \
        --include "posters/*/*.svg" \
        --exclude ".active-bundles" \
        --content-type "image/svg+xml" \
        --cache-control "public, max-age=86400"

    run_cmd aws s3 sync "${dir}/" "s3://${BUCKET}/" \
        --region "${REGION}" \
        --exclude "*" \
        --include "posters/*.png" \
        --include "posters/*/*.png" \
        --exclude ".active-bundles" \
        --content-type "image/png" \
        --cache-control "public, max-age=86400"

    s3_cp "${dir}/site.css" "s3://${BUCKET}/site.css" "text/css" "public, max-age=86400"

    s3_cp "${dir}/sitemap.xml" "s3://${BUCKET}/sitemap.xml" "application/xml" "public, max-age=300, must-revalidate"
    s3_cp "${dir}/marketing-feed.json" "s3://${BUCKET}/marketing-feed.json" "application/json" "public, max-age=300, must-revalidate"
    run_cmd aws s3 sync "${dir}/" "s3://${BUCKET}/" \
        --region "${REGION}" \
        --exclude "*" \
        --include "api/v1/*.json" \
        --exclude ".active-bundles" \
        --content-type "application/json" \
        --cache-control "public, max-age=300, must-revalidate"
    s3_cp "${dir}/robots.txt" "s3://${BUCKET}/robots.txt" "text/plain; charset=utf-8" "public, max-age=300, must-revalidate"

    # 3. Upload 2-line service-worker unregister kill-switch directly to S3 (not in site/public/)
    local sw_file
    sw_file="$(mktemp)"
    TMP_WORK="${sw_file}"
    validate_safe_path "${sw_file}"
    printf '%s\n' \
        'self.addEventListener("install",()=>self.skipWaiting());' \
        'self.addEventListener("activate",e=>e.waitUntil(self.registration.unregister()));' \
        > "${sw_file}"
    s3_cp "${sw_file}" "s3://${BUCKET}/service-worker.js" "text/javascript" "no-cache, no-store, must-revalidate"
    rm -f -- "${sw_file}"
    TMP_WORK=''

    # *.html goes last of all uploads (RM-06).
    run_cmd aws s3 sync "${dir}/" "s3://${BUCKET}/" \
        --region "${REGION}" \
        --exclude "*" \
        --include "*.html" \
        --exclude ".active-bundles" \
        --content-type "text/html; charset=utf-8" \
        --cache-control "public, max-age=300, must-revalidate"
    phase_done 3

    # 4. Invalidate CloudFront distribution
    run_cmd aws cloudfront create-invalidation \
        --distribution-id "${DIST_ID}" \
        --paths "/*"
    phase_done 4

    # 5. Post-deploy live smoke + 100%-route LayoutAudit verification, then the live commit read-back (RM-08)
    run_post_deploy_layout_gate "${dir}" "${LIVE_URL}"
    verify_live_build "${dir}/api/v1/build.json" "${LIVE_URL}"
    phase_done 5
    print_timing
}

# Records that stage N finished now: 1 pre_gate, 2 snapshot, 3 upload, 4 invalidate, 5 post_gate.
phase_done() {
    local now
    now=$((SECONDS - TIMING_T0))
    case "$1" in
        1) T_PRE="${now}" ;;
        2) T_SNAP="${now}" ;;
        3) T_UPLOAD="${now}" ;;
        4) T_INV="${now}" ;;
        5) T_POST="${now}" ;;
    esac
    TIMING_DONE="$1"
}

# Prints the timing line for elapsed time NOW (seconds since deploy_site started). Finished stages keep
# their recorded end. The stage in progress when the deploy stopped ends at NOW, so a failure is charged
# to the stage that failed; stages after it take zero time.
# Cumulative end of stage $1: its recorded mark ($3) if finished, NOW ($2) if it is the stage in
# progress, otherwise the previous stage's end ($4), so later stages take zero time.
stage_end() {
    if [ "$1" -le "${TIMING_DONE}" ]; then
        printf '%s\n' "$3"
    elif [ "$1" -eq "$((TIMING_DONE + 1))" ]; then
        printf '%s\n' "$2"
    else
        printf '%s\n' "$4"
    fi
}

timing_report() {
    local now="$1"
    local e1 e2 e3 e4 e5
    e1="$(stage_end 1 "${now}" "${T_PRE}" 0)"
    e2="$(stage_end 2 "${now}" "${T_SNAP}" "${e1}")"
    e3="$(stage_end 3 "${now}" "${T_UPLOAD}" "${e2}")"
    e4="$(stage_end 4 "${now}" "${T_INV}" "${e3}")"
    e5="$(stage_end 5 "${now}" "${T_POST}" "${e4}")"
    printf 'deploy: timing pre_gate=%s snapshot=%s upload=%s invalidate=%s post_gate=%s total=%s\n' \
        "${e1}" "$((e2 - e1))" "$((e3 - e2))" "$((e4 - e3))" "$((e5 - e4))" "${now}"
}

# Called on success from deploy_site and on exit from cleanup; prints once.
print_timing() {
    if [ -z "${TIMING_T0}" ]; then
        return 0
    fi
    timing_report "$((SECONDS - TIMING_T0))"
    TIMING_T0=''
}

# A full 40-hex git commit. build_json.rs writes "unknown" when no stamp is set, so that is refused too.
is_full_commit() {
    [[ "$1" =~ ^[0-9a-f]{40}$ ]]
}

# Fails unless the file is one JSON object with exactly one top-level "commit" key. The object view hides a
# duplicate key (jq keeps the last value), so the stream counts every top-level "commit" key. A nested one is not counted.
one_commit_key() {
    local body="$1"
    jq -n --stream -e '[inputs | select(length == 2 and (.[0] | length) == 1 and (.[0] | first) == "commit")] | length == 1' "${body}" > /dev/null || return 1
    jq -e -s 'if length == 1 then .[0] | objects | true else false end' "${body}" > /dev/null || return 1
}

# RM-08: the live site must serve the commit this build was made from.
# Both commits must be full 40-hex strings. Each try has a connect and total time limit; up to 3 tries
# cover the edge cache going stale after invalidation (cache-bust query and no-cache header).
# Fails closed on a missing, hung, non-JSON or non-matching live file.
verify_live_build() {
    local local_json="$1"
    local url="$2"
    local want=''
    local attempt=1
    local live_file=''
    # Unset means 5 s. Set but empty is refused: `-` (not `:-`) keeps the empty value, and it fails the digits test.
    # At most 3 digits and at most 120 s, so a typo cannot stall the deploy.
    local delay="${READBACK_DELAY-5}"
    if ! [[ "${delay}" =~ ^[0-9]{1,3}$ ]] || [ "${delay}" -gt 120 ]; then
        err "read-back refused: READBACK_DELAY must be whole seconds from 0 to 120, got '${delay}'"
        return 1
    fi
    if [ "${DRY_RUN}" -eq 1 ]; then
        printf 'deploy: dry-run, would check live build commit at %s/api/v1/build.json against %s\n' "${url%/}" "${local_json}"
        return 0
    fi
    if ! command -v jq >/dev/null 2>&1; then
        err "read-back refused: jq not found on PATH"
        return 1
    fi
    # The match runs inside jq. Command substitution would strip a trailing newline before any shell check
    # saw it, so a newline-suffixed commit is refused here. \A and \z anchor the whole string; $ would
    # match before a newline.
    # -s reads every document: exactly one object is accepted, so a second document cannot hide behind the last output.
    if ! one_commit_key "${local_json}"; then
        err "read-back refused: ${local_json} is not one object with exactly one commit key"
        return 1
    fi
    if ! want="$(jq -er -s 'if length == 1 then .[0] | objects | .commit | strings | select(length == 40 and test("\\A[0-9a-f]{40}\\z")) else empty end' "${local_json}" 2>/dev/null)"; then
        err "read-back refused: no full 40-hex commit string in local ${local_json}"
        return 1
    fi
    if ! is_full_commit "${want}"; then
        err "read-back refused: local build commit '${want}' is not a full 40-hex commit"
        return 1
    fi
    live_file="$(mktemp)"
    TMP_WORK="${live_file}"
    while [ "${attempt}" -le 3 ]; do
        # The body goes to a file; jq compares the commit with the local one. A non-JSON body, a missing commit or any other commit fails the try.
        if curl -fsS --connect-timeout 5 --max-time 20 --max-filesize 65536 -H 'Cache-Control: no-cache' "${url%/}/api/v1/build.json?c=${want}" > "${live_file}" &&
            one_commit_key "${live_file}" &&
            jq -e -s --arg want "${want}" 'if length == 1 then .[0] | objects | .commit == $want else false end' "${live_file}" > /dev/null; then
            rm -f -- "${live_file}"
            TMP_WORK=''
            printf 'deploy: live build commit verified: %s\n' "${want}"
            return 0
        fi
        if [ "${attempt}" -lt 3 ]; then
            sleep "${delay}"
        fi
        attempt=$((attempt + 1))
    done
    rm -f -- "${live_file}"
    TMP_WORK=''
    err "read-back failed after 3 tries: the live build.json does not serve commit ${want}"
    return 1
}

write_fixture_bundle() {
    local dir="$1"
    local pack="$2"
    validate_pack_name "${pack}" || return 1
    local prefix="${pack//-/_}"
    mkdir -p "${dir}/${pack}" # bashrs disable-line=SEC010
    printf 'export default 0;\n' > "${dir}/${pack}/${prefix}_boot.0123456789abcdef.js"
    printf 'export default 0;\n' > "${dir}/${pack}/${prefix}_web.0123456789abcdef.js"
    printf 'wasm' > "${dir}/${pack}/${prefix}_web_bg.0123456789abcdef.wasm"
}

# Test doubles for the external tools. Each call is logged as "<tool> <cwd> <args>"
# (cargo also logs its audit variables); the tool named by STUB_FAIL exits 1.
# The curl double fails only the HEAD smoke call.
write_tool_stubs() {
    local bin="$1"
    validate_safe_path "${bin}" || return 1
    mkdir -p "${bin}" # bashrs disable-line=SEC010
    cat > "${bin}/stub" <<'STUB'
#!/usr/bin/env bash
tool="${0##*/}"
printf '%s %s %s\n' "${tool}" "${PWD}" "$*" >> "${STUB_CALLS:?}"
if [ "${tool}" = "cargo" ]; then
    printf 'audit %s [%s]\n' "${LAYOUT_AUDIT_PUBLIC_DIR:-}" "${LAYOUT_AUDIT_BASE_URL:-}" >> "${STUB_CALLS:?}"
fi
if [ "${tool}" = "curl" ]; then
    case "$*" in
        *build.json*)
            case "${STUB_LIVE_BUILD:?}" in
                HANG) exit 28 ;;
                HTTP_404|HTTP_500) exit 22 ;;
            esac
            [ -f "${STUB_LIVE_BUILD}" ] || exit 22
            cat "${STUB_LIVE_BUILD}"
            exit 0
            ;;
    esac
fi
if [ "${tool}" = "curl" ] && [ "${1:-}" != "-fsSI" ]; then
    printf '404|text/html'
    exit 0
fi
if [ "${tool}" = "aws" ] && [ "${1:-}" = "s3api" ]; then
    printf 'application/wasm\t%s\n' "${STUB_WASM_ENCODING:-None}"
fi
[ "${tool}" != "${STUB_FAIL:-}" ]
STUB
    chmod 0755 "${bin}/stub"
    # The live build.json the curl double serves unless a case plants another one (same commit as the self-test site).
    cat > "${bin}/live-build.json" <<'LIVE_BUILD'
{"commit":"0123456789abcdef0123456789abcdef01234567","commit_time":"2026-01-01T00:00:00Z"}
LIVE_BUILD
    local tool
    for tool in aws cargo curl probador; do
        cp "${bin}/stub" "${bin}/${tool}"
    done
}

# Runs a command with the test doubles first on PATH and placeholder deploy targets.
# Refuses to run it unless every external tool resolves to its double.
with_stubbed_tools() {
    local bin="$1"
    local fail_tool="$2"
    local calls="$3"
    shift 3
    (
        set -e
        : > "${calls}"
        PATH="${bin}:${PATH}"
        expected="$(printf '%s\n' "${bin}/aws" "${bin}/cargo" "${bin}/curl" "${bin}/probador")"
        if [ "$(command -v aws cargo curl probador)" != "${expected}" ]; then
            die "self-test failed: external tools are not all stubbed"
        fi
        export STUB_FAIL="${fail_tool}"
        export STUB_CALLS="${calls}"
        export STUB_WASM_ENCODING="${STUB_WASM_ENCODING_OVERRIDE:-$(detect_wasm_encoding)}"
        export STUB_LIVE_BUILD="${STUB_LIVE_BUILD_OVERRIDE:-${bin}/live-build.json}"
        BUCKET='self-test.invalid'
        DIST_ID='SELFTEST'
        LIVE_URL='https://self-test.invalid'
        "$@"
    )
}

# One planted read-back failure (curl double mode $4): verify_live_build must fail, make exactly 3 curl
# tries, and every try must carry the connect and total time limits.
check_readback_failure() {
    local stubs="$1"
    local call_log="$2"
    local public="$3"
    local mode="$4"
    : > "${call_log}"
    if ! STUB_LIVE_BUILD_OVERRIDE="${mode}" must_fail with_stubbed_tools "${stubs}" none "${call_log}" verify_live_build "${public}/api/v1/build.json" "https://self-test.invalid"; then
        die "self-test failed: live read-back accepted ${mode}"
    fi
    if [ "$(grep -c 'build.json' "${call_log}")" -ne 3 ]; then
        die "self-test failed: live read-back did not make 3 tries on ${mode}"
    fi
    if ! grep -qF -- '--connect-timeout 5 --max-time 20' "${call_log}"; then
        die "self-test failed: live read-back ran curl without the time limits on ${mode}"
    fi
}

# A real (not dry-run) deploy whose gate step fails must exit non-zero and publish nothing.
self_test_gate_failures() {
    local work="$1"
    local public="$2"
    local stubs="${work}/bin"
    local calls="${work}/calls.log"
    local log="${work}/stub.log"
    local tool=''
    local rc=0
    write_tool_stubs "${stubs}"
    # No `if`, `||` or `&&` around the deploy runs: each switches errexit off inside the code under test.
    for tool in probador cargo; do
        set +e
        with_stubbed_tools "${stubs}" "${tool}" "${calls}" deploy_site "${public}" > "${log}" 2>&1
        rc=$?
        set -e
        if [ "${rc}" -eq 0 ]; then
            die "self-test failed: deploy exited 0 with a failing ${tool} gate step"
        fi
        if ! grep -q "^${tool} " "${calls}"; then
            die "self-test failed: the ${tool} gate step never ran"
        fi
        if grep -q '^aws ' "${calls}"; then
            die "self-test failed: published despite a failing ${tool} gate step"
        fi
    done
    # Positive control: with every step passing, the same deploy publishes and tests from the crate directory.
    set +e
    with_stubbed_tools "${stubs}" none "${calls}" deploy_site "${public}" > "${log}" 2>&1
    rc=$?
    set -e
    if [ "${rc}" -ne 0 ] || ! grep -q '^aws ' "${calls}"; then
        die "self-test failed: stubbed deploy with passing gates did not publish"
    fi
    if ! grep -q '^aws .* s3api head-object ' "${calls}" ||
        ! grep -q '^aws .* cloudfront create-invalidation ' "${calls}"; then
        die "self-test failed: passing deploy skipped the .wasm read-back or the CDN invalidation"
    fi
    local crate_dir
    crate_dir="$(dirname "${E2E_MANIFEST}")"
    if ! grep -qFx "cargo ${crate_dir} test --locked" "${calls}" ||
        ! grep -qFx "cargo ${crate_dir} test --locked --test layout_audit" "${calls}"; then
        die "self-test failed: E2E tests were not run from the crate directory"
    fi
    if ! grep -qFx "audit ${public} []" "${calls}" ||
        ! grep -qFx "audit ${public} [https://self-test.invalid]" "${calls}"; then
        die "self-test failed: E2E tests did not receive the audit directory and URL"
    fi
    # RM-08: the live build.json read-back passes on the same commit and fails closed on three planted cases.
    local live_other="${work}/live-other.json"
    local live_bad="${work}/live-bad.json"
    cat > "${live_other}" <<'LIVE_OTHER'
{"commit":"ffffffffffffffffffffffffffffffffffffffff","commit_time":"2026-01-01T00:00:00Z"}
LIVE_OTHER
    cat > "${live_bad}" <<'LIVE_BAD'
{"commit":
LIVE_BAD
    if ! with_stubbed_tools "${stubs}" none "${calls}" verify_live_build "${public}/api/v1/build.json" "https://self-test.invalid"; then
        die "self-test failed: live read-back rejected the matching commit"
    fi
    if ! STUB_LIVE_BUILD_OVERRIDE="${live_other}" must_fail with_stubbed_tools "${stubs}" none "${calls}" verify_live_build "${public}/api/v1/build.json" "https://self-test.invalid"; then
        die "self-test failed: live read-back accepted a different commit"
    fi
    if ! STUB_LIVE_BUILD_OVERRIDE="${work}/live-missing.json" must_fail with_stubbed_tools "${stubs}" none "${calls}" verify_live_build "${public}/api/v1/build.json" "https://self-test.invalid"; then
        die "self-test failed: live read-back accepted a missing build.json"
    fi
    if ! STUB_LIVE_BUILD_OVERRIDE="${live_bad}" must_fail with_stubbed_tools "${stubs}" none "${calls}" verify_live_build "${public}/api/v1/build.json" "https://self-test.invalid"; then
        die "self-test failed: live read-back accepted invalid JSON"
    fi
    # Unknown or empty commits on either side are refused: "unknown" is what build_json.rs writes with no stamp.
    local f_live_unknown="${work}/live-unknown.json"
    local f_live_empty="${work}/live-empty.json"
    local f_local_unknown="${work}/local-unknown.json"
    local f_local_empty="${work}/local-empty.json"
    cat > "${f_live_unknown}" <<'LIVE_UNKNOWN'
{"commit":"unknown","commit_time":"2026-01-01T00:00:00Z"}
LIVE_UNKNOWN
    cat > "${f_live_empty}" <<'LIVE_EMPTY'
{"commit":"","commit_time":"2026-01-01T00:00:00Z"}
LIVE_EMPTY
    cat > "${f_local_unknown}" <<'LOCAL_UNKNOWN'
{"commit":"unknown","commit_time":"2026-01-01T00:00:00Z"}
LOCAL_UNKNOWN
    cat > "${f_local_empty}" <<'LOCAL_EMPTY'
{"commit":"","commit_time":"2026-01-01T00:00:00Z"}
LOCAL_EMPTY
    if ! STUB_LIVE_BUILD_OVERRIDE="${f_live_unknown}" must_fail with_stubbed_tools "${stubs}" none "${calls}" verify_live_build "${public}/api/v1/build.json" "https://self-test.invalid"; then
        die "self-test failed: live read-back accepted an unknown commit"
    fi
    if ! STUB_LIVE_BUILD_OVERRIDE="${f_live_empty}" must_fail with_stubbed_tools "${stubs}" none "${calls}" verify_live_build "${public}/api/v1/build.json" "https://self-test.invalid"; then
        die "self-test failed: live read-back accepted an empty commit"
    fi
    if ! must_fail with_stubbed_tools "${stubs}" none "${calls}" verify_live_build "${f_local_unknown}" "https://self-test.invalid"; then
        die "self-test failed: read-back compared against an unknown local commit"
    fi
    if ! must_fail with_stubbed_tools "${stubs}" none "${calls}" verify_live_build "${f_local_empty}" "https://self-test.invalid"; then
        die "self-test failed: read-back compared against an empty local commit"
    fi
    # A local or live commit with a trailing newline is not a full commit, even though the newline is
    # invisible once command substitution strips it.
    local f_local_newline="${work}/local-newline.json"
    local f_live_newline="${work}/live-newline.json"
    cat > "${f_local_newline}" <<'LOCAL_NEWLINE'
{"commit":"0123456789abcdef0123456789abcdef01234567\n","commit_time":"2026-01-01T00:00:00Z"}
LOCAL_NEWLINE
    cat > "${f_live_newline}" <<'LIVE_NEWLINE'
{"commit":"0123456789abcdef0123456789abcdef01234567\n","commit_time":"2026-01-01T00:00:00Z"}
LIVE_NEWLINE
    if ! must_fail with_stubbed_tools "${stubs}" none "${calls}" verify_live_build "${f_local_newline}" "https://self-test.invalid"; then
        die "self-test failed: read-back accepted a local commit with a trailing newline"
    fi
    if ! STUB_LIVE_BUILD_OVERRIDE="${f_live_newline}" must_fail with_stubbed_tools "${stubs}" none "${calls}" verify_live_build "${public}/api/v1/build.json" "https://self-test.invalid"; then
        die "self-test failed: read-back accepted a live commit with a trailing newline"
    fi
    # A live body with two JSON documents fails whichever one matches (jq -e alone used the last output),
    # and so does a non-object body. A local build.json with two documents is refused too.
    local live_case=''
    local live_idx=0
    local live_multi_wrong="${work}/live-multi-wrong-first.json"
    local live_multi_right="${work}/live-multi-right-first.json"
    local live_array="${work}/live-array.json"
    local live_string="${work}/live-string.json"
    local f_live_bad=''
    cat > "${live_multi_wrong}" <<'LIVE_MULTI_WRONG'
{"commit":"ffffffffffffffffffffffffffffffffffffffff"} {"commit":"0123456789abcdef0123456789abcdef01234567"}
LIVE_MULTI_WRONG
    cat > "${live_multi_right}" <<'LIVE_MULTI_RIGHT'
{"commit":"0123456789abcdef0123456789abcdef01234567"} {"commit":"ffffffffffffffffffffffffffffffffffffffff"}
LIVE_MULTI_RIGHT
    cat > "${live_array}" <<'LIVE_ARRAY'
["0123456789abcdef0123456789abcdef01234567"]
LIVE_ARRAY
    cat > "${live_string}" <<'LIVE_STRING'
"0123456789abcdef0123456789abcdef01234567"
LIVE_STRING
    local live_dup_first="${work}/live-dup-wrong-first.json"
    local live_dup_last="${work}/live-dup-wrong-last.json"
    local live_nested="${work}/live-nested-only.json"
    local live_nested_outer="${work}/live-nested-outer-wrong.json"
    cat > "${live_dup_first}" <<'LIVE_DUP_FIRST'
{"commit":"ffffffffffffffffffffffffffffffffffffffff","commit":"0123456789abcdef0123456789abcdef01234567"}
LIVE_DUP_FIRST
    cat > "${live_dup_last}" <<'LIVE_DUP_LAST'
{"commit":"0123456789abcdef0123456789abcdef01234567","commit":"ffffffffffffffffffffffffffffffffffffffff"}
LIVE_DUP_LAST
    cat > "${live_nested}" <<'LIVE_NESTED'
{"meta":{"commit":"0123456789abcdef0123456789abcdef01234567"}}
LIVE_NESTED
    cat > "${live_nested_outer}" <<'LIVE_NESTED_OUTER'
{"meta":{"commit":"0123456789abcdef0123456789abcdef01234567"},"commit":"ffffffffffffffffffffffffffffffffffffffff"}
LIVE_NESTED_OUTER
    for f_live_bad in "${live_multi_wrong}" "${live_multi_right}" "${live_array}" "${live_string}" \
        "${live_dup_first}" "${live_dup_last}" "${live_nested}" "${live_nested_outer}"; do
        if ! STUB_LIVE_BUILD_OVERRIDE="${f_live_bad}" must_fail with_stubbed_tools "${stubs}" none "${calls}" verify_live_build "${public}/api/v1/build.json" "https://self-test.invalid"; then
            die "self-test failed: live read-back accepted a body that is not one object with one commit key: ${f_live_bad}"
        fi
    done
    # Local side: the same duplicate and nested cases, and two documents, are refused before any curl try.
    local f_local_multi="${work}/local-multi.json"
    local f_local_dup_first="${work}/local-dup-wrong-first.json"
    local f_local_dup_last="${work}/local-dup-wrong-last.json"
    local f_local_nested="${work}/local-nested-only.json"
    cat > "${f_local_multi}" <<'LOCAL_MULTI'
{"commit":"0123456789abcdef0123456789abcdef01234567"} {"commit":"ffffffffffffffffffffffffffffffffffffffff"}
LOCAL_MULTI
    cat > "${f_local_dup_first}" <<'LOCAL_DUP_FIRST'
{"commit":"ffffffffffffffffffffffffffffffffffffffff","commit":"0123456789abcdef0123456789abcdef01234567"}
LOCAL_DUP_FIRST
    cat > "${f_local_dup_last}" <<'LOCAL_DUP_LAST'
{"commit":"0123456789abcdef0123456789abcdef01234567","commit":"ffffffffffffffffffffffffffffffffffffffff"}
LOCAL_DUP_LAST
    cat > "${f_local_nested}" <<'LOCAL_NESTED'
{"meta":{"commit":"0123456789abcdef0123456789abcdef01234567"}}
LOCAL_NESTED
    for f_local_bad in "${f_local_multi}" "${f_local_dup_first}" "${f_local_dup_last}" "${f_local_nested}"; do
        if ! must_fail with_stubbed_tools "${stubs}" none "${calls}" verify_live_build "${f_local_bad}" "https://self-test.invalid"; then
            die "self-test failed: read-back accepted a local build.json that is not one object with one commit key: ${f_local_bad}"
        fi
    done
    # A nested "commit" beside the one top-level commit is not a duplicate: this body passes on both sides.
    # A counter of nested keys would refuse it, so this case is what fails that mutant.
    local f_nested_ok="${work}/nested-ok.json"
    cat > "${f_nested_ok}" <<'NESTED_OK'
{"meta":{"commit":"0123456789abcdef0123456789abcdef01234567"},"commit":"0123456789abcdef0123456789abcdef01234567"}
NESTED_OK
    if ! STUB_LIVE_BUILD_OVERRIDE="${f_nested_ok}" with_stubbed_tools "${stubs}" none "${calls}" verify_live_build "${public}/api/v1/build.json" "https://self-test.invalid"; then
        die "self-test failed: live read-back rejected a nested commit beside the top-level commit"
    fi
    if ! with_stubbed_tools "${stubs}" none "${calls}" verify_live_build "${f_nested_ok}" "https://self-test.invalid"; then
        die "self-test failed: local read-back rejected a nested commit beside the top-level commit"
    fi
    # READBACK_DELAY must be whole seconds from 0 to 120; a bad, empty or over-long value is refused before any curl try.
    local bad_delay=''
    for bad_delay in '5s' '' '121' '1000'; do
        set +e
        READBACK_DELAY="${bad_delay}" with_stubbed_tools "${stubs}" none "${calls}" verify_live_build "${public}/api/v1/build.json" "https://self-test.invalid" > "${log}" 2>&1
        rc=$?
        set -e
        if [ "${rc}" -eq 0 ] || grep -q 'build.json' "${calls}"; then
            die "self-test failed: READBACK_DELAY accepted the value '${bad_delay}'"
        fi
    done
    # A hung endpoint (curl 28), and HTTP 404 and 500 (curl -f 22): each fails after 3 tries, every try with the time limits.
    check_readback_failure "${stubs}" "${calls}" "${public}" HANG
    check_readback_failure "${stubs}" "${calls}" "${public}" HTTP_404
    check_readback_failure "${stubs}" "${calls}" "${public}" HTTP_500
    # A deploy whose read-back fails exits non-zero: a `|| true` on the read-back must fail this test.
    set +e
    STUB_LIVE_BUILD_OVERRIDE="${live_other}" with_stubbed_tools "${stubs}" none "${calls}" deploy_site "${public}" > "${log}" 2>&1
    rc=$?
    set -e
    if [ "${rc}" -eq 0 ]; then
        die "self-test failed: deploy exited 0 when the live commit is not the built commit"
    fi
    # A compressed .wasm stored without its encoding fails the deploy before the CDN is invalidated.
    set +e
    STUB_WASM_ENCODING_OVERRIDE='None' with_stubbed_tools "${stubs}" none "${calls}" deploy_site "${public}" > "${log}" 2>&1
    rc=$?
    set -e
    if [ "${rc}" -eq 0 ]; then
        die "self-test failed: deploy exited 0 with an uploaded .wasm that has no Content-Encoding"
    fi
    if ! grep -q '^aws .* s3api head-object ' "${calls}"; then
        die "self-test failed: the uploaded .wasm was never fetched back"
    fi
    if grep -q '^aws .* cloudfront create-invalidation ' "${calls}"; then
        die "self-test failed: CDN invalidated despite a .wasm with no Content-Encoding"
    fi
    # The gate functions also fail closed when a caller's `if` or `||` switches errexit off.
    for tool in probador cargo; do
        if ! must_fail with_stubbed_tools "${stubs}" "${tool}" "${calls}" run_pre_deploy_layout_gate "${public}"; then
            die "self-test failed: pre-deploy gate ignored a failing ${tool}"
        fi
    done
    if ! must_fail with_stubbed_tools "${stubs}" curl "${calls}" run_post_deploy_layout_gate "${public}"; then
        die "self-test failed: post-deploy gate ignored a failing curl"
    fi
    if ! must_fail with_stubbed_tools "${stubs}" none "${calls}" run_pre_deploy_layout_gate "${public}/../empty"; then
        die "self-test failed: pre-deploy gate accepted a traversal path"
    fi
    if ! must_fail require_glob "${public}/../empty" "apr/*.apr"; then
        die "self-test failed: asset check accepted a traversal path"
    fi
}

self_test() {
    local work
    # The read-back retries sleep between tries; the self-test runs them without the delay.
    export READBACK_DELAY=0
    work="$(mktemp -d)"
    TMP_WORK="${work}"
    # 1. Missing directory refused
    if ! must_fail validate_public_dir "${work}/nope"; then
        die "self-test failed: missing dir accepted"
    fi
    # 2. Missing api/v1/*.json and robots.txt refused
    mkdir -p "${work}/empty/img" "${work}/empty/apr" "${work}/empty/games-apr" "${work}/empty/api/v1"
    printf '<!DOCTYPE html><html></html>\n' > "${work}/empty/index.html"
    printf '<urlset/>\n' > "${work}/empty/sitemap.xml"
    printf '{"items":[]}\n' > "${work}/empty/marketing-feed.json"
    if ! must_fail validate_public_dir "${work}/empty"; then
        die "self-test failed: missing api/v1/catalog.json accepted"
    fi
    printf '{"items":[]}\n' > "${work}/empty/api/v1/catalog.json"
    if ! must_fail validate_public_dir "${work}/empty"; then
        die "self-test failed: missing api/v1/surfaces.json accepted"
    fi
    printf '{"surfaces":[]}\n' > "${work}/empty/api/v1/surfaces.json"
    if ! must_fail validate_public_dir "${work}/empty"; then
        die "self-test failed: missing api/v1/sim-index.json accepted"
    fi
    printf '{"simulations":[]}\n' > "${work}/empty/api/v1/sim-index.json"
    if ! must_fail validate_public_dir "${work}/empty"; then
        die "self-test failed: missing api/v1/build.json accepted"
    fi
    cat > "${work}/empty/api/v1/build.json" <<'BUILD_JSON'
{"commit":"0123456789abcdef0123456789abcdef01234567","commit_time":"2026-01-01T00:00:00Z"}
BUILD_JSON
    if ! must_fail validate_public_dir "${work}/empty"; then
        die "self-test failed: missing robots.txt accepted"
    fi
    # 3. Missing posters/site-og.png and per-category PNGs refused
    printf 'User-agent: *\n' > "${work}/empty/robots.txt"
    printf 'body{}\n' > "${work}/empty/site.css"
    printf '<svg/>\n' > "${work}/empty/favicon.svg"
    printf '<svg/>\n' > "${work}/empty/img/paiml-logo.svg"
    if ! must_fail validate_public_dir "${work}/empty"; then
        die "self-test failed: missing posters/site-og.png accepted"
    fi
    mkdir -p "${work}/empty/posters"
    printf '\211PNG\r\n\032\n' > "${work}/empty/posters/site-og.png"
    printf '\n' > "${work}/empty/.active-bundles"
    if ! must_fail validate_public_dir "${work}/empty"; then
        die "self-test failed: missing per-category poster PNGs accepted"
    fi
    local pcat=''
    for pcat in ${POSTER_CATEGORIES}; do
        mkdir -p "${work}/empty/posters/${pcat}"
        printf '\211PNG\r\n\032\n' > "${work}/empty/posters/${pcat}/sample.png"
    done
    rm -f "${work}/empty/.active-bundles"
    if ! must_fail validate_public_dir "${work}/empty"; then
        die "self-test failed: missing .active-bundles accepted"
    fi
    # 4. Blank .active-bundles refused
    printf '\n' > "${work}/empty/.active-bundles"
    if ! must_fail validate_public_dir "${work}/empty"; then
        die "self-test failed: empty .active-bundles accepted"
    fi
    # 5. Traversal/invalid pack name refused
    printf '../evil\n' > "${work}/empty/.active-bundles"
    if ! must_fail validate_public_dir "${work}/empty"; then
        die "self-test failed: invalid pack name accepted"
    fi
    # 5b. Duplicate pack name refused
    printf 'sim\nsim\n' > "${work}/empty/.active-bundles"
    if ! must_fail validate_public_dir "${work}/empty"; then
        die "self-test failed: duplicate pack name accepted"
    fi
    # 6. Missing active WASM bundle refused
    printf 'sim\ngames2d\narcade-pack-01\nnb-pack-01\nnb-pack-02\nnb-pack-03\nmp4-export\n' > "${work}/empty/.active-bundles"
    if ! must_fail validate_public_dir "${work}/empty"; then
        die "self-test failed: missing active WASM bundle accepted"
    fi
    # 6b. Zero-byte active WASM/JS asset refused
    write_fixture_bundle "${work}/empty" "sim"
    write_fixture_bundle "${work}/empty" "games2d"
    write_fixture_bundle "${work}/empty" "arcade-pack-01"
    write_fixture_bundle "${work}/empty" "nb-pack-01"
    write_fixture_bundle "${work}/empty" "nb-pack-02"
    write_fixture_bundle "${work}/empty" "nb-pack-03"
    write_fixture_bundle "${work}/empty" "mp4-export"
    : > "${work}/empty/sim/sim_boot.0123456789abcdef.js"
    if ! must_fail validate_public_dir "${work}/empty"; then
        die "self-test failed: empty active JS accepted"
    fi
    # 7. Anti-vacuity (< 100 HTML pages) refused
    write_fixture_bundle "${work}/empty" "sim"
    printf 'APR1' > "${work}/empty/apr/ols-regression.apr"
    printf 'APR1' > "${work}/empty/games-apr/game-hunter.apr"
    if ! must_fail validate_public_dir "${work}/empty"; then
        die "self-test failed: vacuous build accepted"
    fi
    # 7b. Pre-deploy and post-deploy gates fail closed on known-bad inputs
    mkdir -p "${work}/no-routes"
    if ! must_fail run_pre_deploy_layout_gate "${work}/nope"; then
        die "self-test failed: pre-deploy gate accepted missing dir"
    fi
    if ! must_fail run_pre_deploy_layout_gate "${work}/no-routes"; then
        die "self-test failed: pre-deploy gate accepted 0-route dir"
    fi
    if ! must_fail run_pre_deploy_layout_gate "${work}/empty" "${work}/missing-Cargo.toml"; then
        die "self-test failed: pre-deploy gate accepted missing E2E manifest"
    fi
    if ! must_fail run_pre_deploy_layout_gate "${work}/empty" "${E2E_MANIFEST}" "${work}/missing.yaml"; then
        die "self-test failed: pre-deploy gate accepted missing probar playbook"
    fi
    if ! must_fail run_post_deploy_layout_gate "${work}/empty" "not-a-url"; then
        die "self-test failed: post-deploy gate accepted invalid LIVE_URL"
    fi
    if ! must_fail bash "${SCRIPT_DIR}/deploy.sh" --skip-e2e; then
        die "self-test failed: --skip-e2e backdoor was not refused"
    fi
    # 7c. Styled-404 post-deploy probe fails closed on non-404, non-HTML, or raw S3 XML errors
    local body_ok="${work}/404-ok.html"
    local body_s3="${work}/404-s3.xml"
    local body_xml="${work}/404-xml.html"
    printf '<!DOCTYPE html><html><body><h1>Resource Not Found</h1></body></html>\n' > "${body_ok}"
    printf '<?xml version="1.0"?><Error><Code>NoSuchKey</Code></Error>\n' > "${body_s3}"
    printf '<html><body>application/xml leak</body></html>\n' > "${body_xml}"
    if ! must_fail validate_styled_404_response "200" "text/html; charset=utf-8" "${body_ok}"; then
        die "self-test failed: 404 probe accepted HTTP 200"
    fi
    if ! must_fail validate_styled_404_response "404" "application/xml" "${body_ok}"; then
        die "self-test failed: 404 probe accepted application/xml Content-Type"
    fi
    if ! must_fail validate_styled_404_response "404" "text/html; charset=utf-8" "${body_s3}"; then
        die "self-test failed: 404 probe accepted NoSuchKey body"
    fi
    if ! must_fail validate_styled_404_response "404" "text/html; charset=utf-8" "${body_xml}"; then
        die "self-test failed: 404 probe accepted application/xml body"
    fi
    if ! validate_styled_404_response "404" "text/html; charset=utf-8" "${body_ok}"; then
        die "self-test failed: 404 probe rejected valid styled 404 response"
    fi
    # 8. Dry-run succeeds on valid >= 100 HTML fixture, syncs active packs, excludes .active-bundles
    local i=1
    while [ "${i}" -le 105 ]; do
        printf '<!DOCTYPE html><html></html>\n' > "${work}/empty/p${i}.html"
        i=$((i+1))
    done
    local dry_log="${work}/dry.log"
    DRY_RUN=1
    deploy_site "${work}/empty" > "${dry_log}"
    DRY_RUN=0
    local pat_js='arcade-pack-01/arcade_pack_01_*.js'
    local pat_wasm='arcade-pack-01/arcade_pack_01_*.wasm'
    if ! grep -qF "${pat_js}" "${dry_log}"; then
        die "self-test failed: active pack js include missing"
    fi
    if ! grep -qF "${pat_wasm}" "${dry_log}"; then
        die "self-test failed: active pack wasm include missing"
    fi
    if ! grep -q -- '--exclude .active-bundles' "${dry_log}"; then
        die "self-test failed: .active-bundles exclusion missing"
    fi
    if grep -q 's3 cp .*\.active-bundles' "${dry_log}"; then
        die "self-test failed: .active-bundles uploaded via s3 cp"
    fi
    if ! grep -qF 'does-not-exist-deploy-probe' "${dry_log}"; then
        die "self-test failed: post-deploy styled-404 probe missing from dry-run"
    fi
    if ! grep -qF 'would check live build commit' "${dry_log}"; then
        die "self-test failed: live build read-back missing from dry-run"
    fi
    if ! grep -qE '^deploy: timing pre_gate=[0-9]+ snapshot=[0-9]+ upload=[0-9]+ invalidate=[0-9]+ post_gate=[0-9]+ total=[0-9]+$' "${dry_log}"; then
        die "self-test failed: timing line missing from dry-run"
    fi
    # A failure at snapshot (phase 2, 12 s in, pre_gate done at 5 s) is charged to snapshot, not to 0 s.
    local timing_unit="${work}/timing-unit.txt"
    TIMING_DONE=1
    T_PRE=5
    timing_report 12 > "${timing_unit}"
    if ! grep -qxF 'deploy: timing pre_gate=5 snapshot=7 upload=0 invalidate=0 post_gate=0 total=12' "${timing_unit}"; then
        die "self-test failed: timing line did not charge the failing stage"
    fi
    TIMING_DONE=0
    local pat_api='api/v1/*.json'
    if ! grep -qF "${pat_api}" "${dry_log}"; then
        die "self-test failed: api/v1/*.json sync missing from dry-run"
    fi
    local pat_png='posters/*/*.png'
    if ! grep -qF "${pat_png}" "${dry_log}" || ! grep -qF 'image/png' "${dry_log}"; then
        die "self-test failed: PNG poster sync missing from dry-run"
    fi
    if ! grep -qE -- '--content-type application/wasm --content-encoding (br|gzip) ' "${dry_log}"; then
        die "self-test failed: the .wasm sync does not set --content-encoding next to application/wasm"
    fi
    if ! grep -qE 'probe_wasm_object_headers s3://[^ /]+/[a-z0-9_-]+/[a-z0-9_]+_web_bg\.[0-9a-f]+\.wasm expects application/wasm (br|gzip)' "${dry_log}"; then
        die "self-test failed: uploaded .wasm read-back missing from dry-run"
    fi
    # RM-06: *.html is uploaded last, so its sync line must follow the .js and .wasm sync lines.
    local html_ln='' js_ln='' wasm_ln=''
    local pat_html='--include *.html'
    local pat_js_glob='_*.js'
    local pat_wasm_glob='_*.wasm'
    html_ln="$(grep -n -F -- "${pat_html}" "${dry_log}" | head -n 1 | cut -d: -f1)"
    js_ln="$(grep -n -F -- "${pat_js_glob}" "${dry_log}" | head -n 1 | cut -d: -f1)"
    wasm_ln="$(grep -n -F -- "${pat_wasm_glob}" "${dry_log}" | head -n 1 | cut -d: -f1)"
    if [ -z "${html_ln}" ] || [ -z "${js_ln}" ] || [ -z "${wasm_ln}" ]; then
        die "self-test failed: html, js or wasm sync line missing from dry-run"
    fi
    if [ "${html_ln}" -le "${js_ln}" ] || [ "${html_ln}" -le "${wasm_ln}" ]; then
        die "self-test failed: html sync runs before the js or wasm sync"
    fi
    local hdr_tab=''
    hdr_tab="$(printf '\t')"
    if ! validate_wasm_object_headers "application/wasm${hdr_tab}br" "br"; then
        die "self-test failed: wasm read-back rejected a correct object"
    fi
    if ! must_fail validate_wasm_object_headers "application/wasm${hdr_tab}None" "br"; then
        die "self-test failed: wasm read-back accepted an object with no Content-Encoding"
    fi
    if ! must_fail validate_wasm_object_headers "application/wasm${hdr_tab}gzip" "br"; then
        die "self-test failed: wasm read-back accepted the wrong Content-Encoding"
    fi
    if ! must_fail validate_wasm_object_headers "binary/octet-stream${hdr_tab}br" "br"; then
        die "self-test failed: wasm read-back accepted the wrong Content-Type"
    fi
    if ! must_fail first_staged_wasm_key "${work}/nope"; then
        die "self-test failed: first_staged_wasm_key accepted an empty stage"
    fi
    # 8b. Verify stage_compressed_wasm helper refuses bad inputs and emits valid compressed payloads
    if ! must_fail stage_compressed_wasm "${work}/nope" "${work}/stage-bad" "gzip"; then
        die "self-test failed: stage_compressed_wasm accepted missing src dir"
    fi
    if ! must_fail stage_compressed_wasm "${work}/empty" "${work}/stage-bad2" "invalid-enc"; then
        die "self-test failed: stage_compressed_wasm accepted invalid encoding"
    fi
    local wasm_test_stage="${work}/wasm-stage-ok"
    mkdir -p "${wasm_test_stage}"
    local enc_ok=''
    enc_ok="$(detect_wasm_encoding)"
    stage_compressed_wasm "${work}/empty" "${wasm_test_stage}" "${enc_ok}"
    local staged_file="${wasm_test_stage}/sim/sim_web_bg.0123456789abcdef.wasm"
    if [ ! -s "${staged_file}" ]; then
        die "self-test failed: staged compressed wasm missing"
    fi
    case "${enc_ok}" in
        gzip)
            if ! gzip -t "${staged_file}"; then
                die "self-test failed: staged gzip wasm failed integrity check"
            fi
            ;;
        br)
            if ! brotli -t "${staged_file}"; then
                die "self-test failed: staged brotli wasm failed integrity check"
            fi
            ;;
    esac
    # 9. Failing inner gate steps stop a deploy before anything is published
    self_test_gate_failures "${work}" "${work}/empty"
    rm -rf -- "${work:?}"
    TMP_WORK=''
    printf 'deploy: self-test PASS\n'
}

main() {
    case "${1:-}" in
        --self-test)
            self_test
            ;;
        --dry-run)
            DRY_RUN=1
            deploy_site "${2:-${PUBLIC_DIR}}"
            ;;
        "")
            deploy_site "${PUBLIC_DIR}"
            ;;
        *)
            die "usage: deploy.sh [--self-test | --dry-run [PUBLIC_DIR]]"
            ;;
    esac
}

main "$@"
