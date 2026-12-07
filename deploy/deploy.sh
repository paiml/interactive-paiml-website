#!/usr/bin/env bash
# deploy.sh -- Non-destructive production cutover for interactive.paiml.com.
# Snapshots S3 -> syncs site/public WITHOUT --delete -> uploads service-worker unregister -> invalidates CloudFront.
set -euo pipefail

BUCKET="${S3_BUCKET:-interactive.paiml.com-production-mces4cme}"
REGION="${AWS_REGION:-us-east-1}"
DIST_ID="${CF_DIST_ID:-ELY820FVFXAFF}"
LIVE_URL="${LIVE_URL:-https://interactive.paiml.com}"
SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
ROOT_DIR="$(dirname "${SCRIPT_DIR}")"
PUBLIC_DIR="${ROOT_DIR}/site/public"
E2E_MANIFEST="${ROOT_DIR}/site/e2e/Cargo.toml"
PLAYBOOK_FILE="${ROOT_DIR}/playbooks/site-e2e.yaml"
DRY_RUN=0
TMP_WORK=""

cleanup() {
    if [ -n "${TMP_WORK}" ] && [ -e "${TMP_WORK}" ]; then
        rm -rf -- "${TMP_WORK:?}"
    fi
}
trap cleanup EXIT

die() {
    printf 'deploy: %s\n' "$1" >&2
    exit 1
}

warn_fail() {
    printf 'deploy: %s\n' "$1" >&2
    return 1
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

require_glob() {
    local dir="$1"
    local glob_pat="$2"
    validate_safe_path "${dir}"
    local search_path="${dir}/${glob_pat}"
    local found
    found="$(find "${dir}" -maxdepth 2 -path "${search_path}" | wc -l | tr -d ' ')"
    if [ "${found}" -lt 1 ]; then
        warn_fail "missing required asset matching ${glob_pat} in ${dir}"
        return 1
    fi
}

validate_public_dir() {
    local dir="$1"
    if [ ! -d "${dir}" ]; then
        warn_fail "missing build directory: ${dir}"
        return 1
    fi
    local req
    for req in index.html sitemap.xml marketing-feed.json robots.txt site.css favicon.svg img/paiml-logo.svg; do
        if [ ! -s "${dir}/${req}" ]; then
            warn_fail "missing or empty required file: ${dir}/${req}"
            return 1
        fi
    done
    require_glob "${dir}" "sim/sim_*.js"
    require_glob "${dir}" "sim/sim_*.wasm"
    require_glob "${dir}" "demos/demos_*.js"
    require_glob "${dir}" "demos/demos_*.wasm"
    require_glob "${dir}" "agents/agents_*.js"
    require_glob "${dir}" "agents/agents_*.wasm"
    require_glob "${dir}" "cloud/cloud_*.js"
    require_glob "${dir}" "cloud/cloud_*.wasm"
    require_glob "${dir}" "apr_rt/apr_rt_*.js"
    require_glob "${dir}" "apr_rt/apr_rt_*.wasm"
    require_glob "${dir}" "bashrs/bashrs_*.js"
    require_glob "${dir}" "bashrs/bashrs_*.wasm"
    require_glob "${dir}" "math/math_*.js"
    require_glob "${dir}" "math/math_*.wasm"
    require_glob "${dir}" "math2/math2_*.js"
    require_glob "${dir}" "math2/math2_*.wasm"
    require_glob "${dir}" "energy/energy_*.js"
    require_glob "${dir}" "energy/energy_*.wasm"
    require_glob "${dir}" "bio/bio_*.js"
    require_glob "${dir}" "bio/bio_*.wasm"
    require_glob "${dir}" "aero/aero_*.js"
    require_glob "${dir}" "aero/aero_*.wasm"
    require_glob "${dir}" "tierb/tierb_*.js"
    require_glob "${dir}" "tierb/tierb_*.wasm"
    require_glob "${dir}" "chaos/chaos_*.js"
    require_glob "${dir}" "chaos/chaos_*.wasm"
    require_glob "${dir}" "quant/quant_*.js"
    require_glob "${dir}" "quant/quant_*.wasm"
    require_glob "${dir}" "opt/opt_*.js"
    require_glob "${dir}" "opt/opt_*.wasm"
    require_glob "${dir}" "labs/labs_*.js"
    require_glob "${dir}" "labs/labs_*.wasm"
    require_glob "${dir}" "games2d/games2d_*.js"
    require_glob "${dir}" "games2d/games2d_*.wasm"
    require_glob "${dir}" "games3d/games3d_*.js"
    require_glob "${dir}" "games3d/games3d_*.wasm"
    require_glob "${dir}" "dracula3d/dracula3d_*.js"
    require_glob "${dir}" "dracula3d/dracula3d_*.wasm"
    require_glob "${dir}" "gamestudio/gamestudio_*.js"
    require_glob "${dir}" "gamestudio/gamestudio_*.wasm"
    require_glob "${dir}" "apr/*.apr"
    require_glob "${dir}" "games-apr/*.apr"
    local html_count
    html_count="$(find "${dir}" -name '*.html' | wc -l | tr -d ' ')"
    if [ "${html_count}" -lt 100 ]; then
        warn_fail "anti-vacuity refusal: found ${html_count} HTML files in ${dir}, expected >= 100"
        return 1
    fi
}

run_pre_deploy_layout_gate() {
    local dir="$1"
    local manifest="${2:-${E2E_MANIFEST}}"
    local playbook="${3:-${PLAYBOOK_FILE}}"
    validate_safe_path "${dir}"
    validate_safe_path "${manifest}"
    validate_safe_path "${playbook}"
    if [ ! -d "${dir}" ]; then
        warn_fail "pre-deploy gate refused: missing public dir ${dir}"
        return 1
    fi
    local route_count
    route_count="$(find "${dir}" -name 'index.html' | wc -l | tr -d ' ')"
    if [ "${route_count}" -lt 1 ]; then
        warn_fail "pre-deploy gate refused: anti-vacuity found 0 index.html routes in ${dir}"
        return 1
    fi
    if [ ! -f "${manifest}" ]; then
        warn_fail "pre-deploy gate refused: missing E2E manifest ${manifest}"
        return 1
    fi
    if [ ! -f "${playbook}" ]; then
        warn_fail "pre-deploy gate refused: missing probar playbook ${playbook}"
        return 1
    fi
    if [ "${DRY_RUN}" -eq 0 ]; then
        if ! command -v probador >/dev/null 2>&1; then
            warn_fail "pre-deploy gate refused: probador not found on PATH"
            return 1
        fi
        if ! command -v cargo >/dev/null 2>&1; then
            warn_fail "pre-deploy gate refused: cargo not found on PATH"
            return 1
        fi
    fi
    run_cmd probador playbook "${playbook}" --fail-fast --mutate -o "${ROOT_DIR}/target/probar/playbooks"
    run_cmd env LAYOUT_AUDIT_PUBLIC_DIR="${dir}" cargo test --locked --manifest-path "${manifest}"
}

run_post_deploy_layout_gate() {
    local dir="$1"
    local url="${2:-${LIVE_URL}}"
    local manifest="${3:-${E2E_MANIFEST}}"
    validate_safe_path "${dir}"
    validate_safe_path "${manifest}"
    case "${url}" in
        https://*|http://*) ;;
        *)
            warn_fail "post-deploy gate refused: invalid LIVE_URL ${url}"
            return 1
            ;;
    esac
    if [ ! -f "${manifest}" ]; then
        warn_fail "post-deploy gate refused: missing E2E manifest ${manifest}"
        return 1
    fi
    if [ "${DRY_RUN}" -eq 0 ]; then
        if ! command -v curl >/dev/null 2>&1; then
            warn_fail "post-deploy gate refused: curl not found on PATH"
            return 1
        fi
        if ! command -v cargo >/dev/null 2>&1; then
            warn_fail "post-deploy gate refused: cargo not found on PATH"
            return 1
        fi
    fi
    run_cmd curl -fsSI "${url}/"
    run_cmd env LAYOUT_AUDIT_PUBLIC_DIR="${dir}" LAYOUT_AUDIT_BASE_URL="${url}" \
        cargo test --locked --manifest-path "${manifest}" --test layout_audit
}

deploy_site() {
    local dir="$1"
    validate_safe_path "${dir}"
    validate_safe_path "${BUCKET}"
    validate_public_dir "${dir}"
    # 0. Mandatory pre-deploy probar + 100%-route LayoutAudit gate (no bypass flag)
    run_pre_deploy_layout_gate "${dir}"
    if [ "${DRY_RUN}" -eq 0 ] && ! command -v aws >/dev/null 2>&1; then
        die "aws CLI not found on PATH"
    fi

    local stamp="${SOURCE_DATE_EPOCH:-}"
    if [ -z "${stamp}" ]; then
        stamp="$(date -u +%Y%m%dT%H%M%SZ)" # bashrs disable-line=DET002
    fi
    local backup_prefix="s3://${BUCKET}/_backups/pre-cutover-${stamp}/"

    # 1. Pre-cutover snapshot (excludes _backups/ to prevent recursion)
    run_cmd aws s3 sync "s3://${BUCKET}/" "${backup_prefix}" \
        --region "${REGION}" \
        --exclude "_backups/*"

    # 2. Non-destructive upload WITHOUT --delete (preserves all 16 legacy sub-apps)
    run_cmd aws s3 sync "${dir}/" "s3://${BUCKET}/" \
        --region "${REGION}" \
        --exclude "*" \
        --include "*.html" \
        --content-type "text/html; charset=utf-8" \
        --cache-control "public, max-age=300, must-revalidate"

    run_cmd aws s3 cp "${dir}/sitemap.xml" "s3://${BUCKET}/sitemap.xml" \
        --region "${REGION}" \
        --content-type "application/xml" \
        --cache-control "public, max-age=300, must-revalidate"

    run_cmd aws s3 cp "${dir}/marketing-feed.json" "s3://${BUCKET}/marketing-feed.json" \
        --region "${REGION}" \
        --content-type "application/json" \
        --cache-control "public, max-age=300, must-revalidate"

    run_cmd aws s3 cp "${dir}/robots.txt" "s3://${BUCKET}/robots.txt" \
        --region "${REGION}" \
        --content-type "text/plain; charset=utf-8" \
        --cache-control "public, max-age=300, must-revalidate"

    run_cmd aws s3 cp "${dir}/site.css" "s3://${BUCKET}/site.css" \
        --region "${REGION}" \
        --content-type "text/css" \
        --cache-control "public, max-age=86400"

    run_cmd aws s3 sync "${dir}/" "s3://${BUCKET}/" \
        --region "${REGION}" \
        --exclude "*" \
        --include "favicon.svg" \
        --include "img/*.svg" \
        --include "posters/*.svg" \
        --include "posters/*/*.svg" \
        --content-type "image/svg+xml" \
        --cache-control "public, max-age=86400"

    run_cmd aws s3 sync "${dir}/" "s3://${BUCKET}/" \
        --region "${REGION}" \
        --exclude "*" \
        --include "sim/sim_*.js" \
        --include "demos/demos_*.js" \
        --include "agents/agents_*.js" \
        --include "cloud/cloud_*.js" \
        --include "apr_rt/apr_rt_*.js" \
        --include "bashrs/bashrs_*.js" \
        --include "math/math_*.js" \
        --include "math2/math2_*.js" \
        --include "energy/energy_*.js" \
        --include "bio/bio_*.js" \
        --include "aero/aero_*.js" \
        --include "tierb/tierb_*.js" \
        --include "chaos/chaos_*.js" \
        --include "quant/quant_*.js" \
        --include "opt/opt_*.js" \
        --include "labs/labs_*.js" \
        --include "games2d/games2d_*.js" \
        --include "games3d/games3d_*.js" \
        --include "dracula3d/dracula3d_*.js" \
        --include "gamestudio/gamestudio_*.js" \
        --content-type "text/javascript" \
        --cache-control "public, max-age=31536000, immutable"

    run_cmd aws s3 sync "${dir}/" "s3://${BUCKET}/" \
        --region "${REGION}" \
        --exclude "*" \
        --include "sim/sim_*.wasm" \
        --include "demos/demos_*.wasm" \
        --include "agents/agents_*.wasm" \
        --include "cloud/cloud_*.wasm" \
        --include "apr_rt/apr_rt_*.wasm" \
        --include "bashrs/bashrs_*.wasm" \
        --include "math/math_*.wasm" \
        --include "math2/math2_*.wasm" \
        --include "energy/energy_*.wasm" \
        --include "bio/bio_*.wasm" \
        --include "aero/aero_*.wasm" \
        --include "tierb/tierb_*.wasm" \
        --include "chaos/chaos_*.wasm" \
        --include "quant/quant_*.wasm" \
        --include "opt/opt_*.wasm" \
        --include "labs/labs_*.wasm" \
        --include "games2d/games2d_*.wasm" \
        --include "games3d/games3d_*.wasm" \
        --include "dracula3d/dracula3d_*.wasm" \
        --include "gamestudio/gamestudio_*.wasm" \
        --content-type "application/wasm" \
        --cache-control "public, max-age=31536000, immutable"

    run_cmd aws s3 sync "${dir}/" "s3://${BUCKET}/" \
        --region "${REGION}" \
        --exclude "*" \
        --include "apr/*.apr" \
        --include "games-apr/*.apr" \
        --content-type "application/octet-stream" \
        --cache-control "public, max-age=86400"

    # 3. Upload 3-line service-worker unregister kill-switch directly to S3 (not in site/public/)
    local sw_file
    sw_file="$(mktemp)"
    TMP_WORK="${sw_file}"
    validate_safe_path "${sw_file}"
    printf '%s\n' \
        'self.addEventListener("install",()=>self.skipWaiting());' \
        'self.addEventListener("activate",e=>e.waitUntil(self.registration.unregister()));' \
        > "${sw_file}"
    run_cmd aws s3 cp "${sw_file}" "s3://${BUCKET}/service-worker.js" \
        --region "${REGION}" \
        --content-type "text/javascript" \
        --cache-control "no-cache, no-store, must-revalidate"
    rm -f -- "${sw_file}"
    TMP_WORK=""

    # 4. Invalidate CloudFront distribution
    run_cmd aws cloudfront create-invalidation \
        --distribution-id "${DIST_ID}" \
        --paths "/*"

    # 5. Post-deploy live smoke + 100%-route LayoutAudit verification
    run_post_deploy_layout_gate "${dir}" "${LIVE_URL}"
}

self_test() {
    local work
    work="$(mktemp -d)"
    TMP_WORK="${work}"
    # 1. Missing directory refused
    if ! must_fail validate_public_dir "${work}/nope"; then
        die "self-test failed: missing dir accepted"
    fi
    # 2. Missing index.html / robots.txt refused
    mkdir -p "${work}/empty/img" "${work}/empty/sim" "${work}/empty/demos" \
        "${work}/empty/agents" "${work}/empty/cloud" "${work}/empty/apr_rt" \
        "${work}/empty/bashrs" "${work}/empty/math" "${work}/empty/math2" "${work}/empty/energy" \
        "${work}/empty/bio" "${work}/empty/aero" "${work}/empty/tierb" "${work}/empty/chaos" \
        "${work}/empty/quant" "${work}/empty/opt" "${work}/empty/labs" \
        "${work}/empty/games2d" "${work}/empty/games3d" "${work}/empty/dracula3d" "${work}/empty/gamestudio" "${work}/empty/apr" "${work}/empty/games-apr"
    printf '<!DOCTYPE html><html></html>\n' > "${work}/empty/index.html"
    printf '<urlset/>\n' > "${work}/empty/sitemap.xml"
    printf '{"items":[]}\n' > "${work}/empty/marketing-feed.json"
    if ! must_fail validate_public_dir "${work}/empty"; then
        die "self-test failed: missing robots.txt accepted"
    fi
    # 3. Missing WASM bundle refused
    printf 'User-agent: *\n' > "${work}/empty/robots.txt"
    printf 'body{}\n' > "${work}/empty/site.css"
    printf '<svg/>\n' > "${work}/empty/favicon.svg"
    printf '<svg/>\n' > "${work}/empty/img/paiml-logo.svg"
    if ! must_fail validate_public_dir "${work}/empty"; then
        die "self-test failed: missing WASM bundle accepted"
    fi
    # 4. Anti-vacuity (< 100 HTML pages) refused
    printf 'export default 0;\n' > "${work}/empty/sim/sim_boot.0123456789abcdef.js"
    printf 'wasm' > "${work}/empty/sim/sim_web_bg.0123456789abcdef.wasm"
    printf 'export default 0;\n' > "${work}/empty/demos/demos_boot.0123456789abcdef.js"
    printf 'wasm' > "${work}/empty/demos/demos_web_bg.0123456789abcdef.wasm"
    printf 'export default 0;\n' > "${work}/empty/agents/agents_boot.0123456789abcdef.js"
    printf 'wasm' > "${work}/empty/agents/agents_web_bg.0123456789abcdef.wasm"
    printf 'export default 0;\n' > "${work}/empty/cloud/cloud_boot.0123456789abcdef.js"
    printf 'wasm' > "${work}/empty/cloud/cloud_web_bg.0123456789abcdef.wasm"
    printf 'export default 0;\n' > "${work}/empty/apr_rt/apr_rt_boot.0123456789abcdef.js"
    printf 'wasm' > "${work}/empty/apr_rt/apr_rt_web_bg.0123456789abcdef.wasm"
    printf 'export default 0;\n' > "${work}/empty/bashrs/bashrs_boot.0123456789abcdef.js"
    printf 'wasm' > "${work}/empty/bashrs/bashrs_web_bg.0123456789abcdef.wasm"
    printf 'export default 0;\n' > "${work}/empty/math/math_boot.0123456789abcdef.js"
    printf 'wasm' > "${work}/empty/math/math_web_bg.0123456789abcdef.wasm"
    printf 'export default 0;\n' > "${work}/empty/math2/math2_boot.0123456789abcdef.js"
    printf 'wasm' > "${work}/empty/math2/math2_web_bg.0123456789abcdef.wasm"
    printf 'export default 0;\n' > "${work}/empty/energy/energy_boot.0123456789abcdef.js"
    printf 'wasm' > "${work}/empty/energy/energy_web_bg.0123456789abcdef.wasm"
    printf 'export default 0;\n' > "${work}/empty/bio/bio_boot.0123456789abcdef.js"
    printf 'wasm' > "${work}/empty/bio/bio_web_bg.0123456789abcdef.wasm"
    printf 'export default 0;\n' > "${work}/empty/aero/aero_boot.0123456789abcdef.js"
    printf 'wasm' > "${work}/empty/aero/aero_web_bg.0123456789abcdef.wasm"
    printf 'export default 0;\n' > "${work}/empty/tierb/tierb_boot.0123456789abcdef.js"
    printf 'wasm' > "${work}/empty/tierb/tierb_web_bg.0123456789abcdef.wasm"
    printf 'export default 0;\n' > "${work}/empty/chaos/chaos_boot.0123456789abcdef.js"
    printf 'wasm' > "${work}/empty/chaos/chaos_web_bg.0123456789abcdef.wasm"
    printf 'export default 0;\n' > "${work}/empty/quant/quant_boot.0123456789abcdef.js"
    printf 'wasm' > "${work}/empty/quant/quant_web_bg.0123456789abcdef.wasm"
    printf 'export default 0;\n' > "${work}/empty/opt/opt_boot.0123456789abcdef.js"
    printf 'wasm' > "${work}/empty/opt/opt_web_bg.0123456789abcdef.wasm"
    printf 'export default 0;\n' > "${work}/empty/labs/labs_boot.0123456789abcdef.js"
    printf 'wasm' > "${work}/empty/labs/labs_web_bg.0123456789abcdef.wasm"
    printf 'export default 0;\n' > "${work}/empty/games2d/games2d_boot.0123456789abcdef.js"
    printf 'wasm' > "${work}/empty/games2d/games2d_web_bg.0123456789abcdef.wasm"
    printf 'export default 0;\n' > "${work}/empty/games3d/games3d_boot.0123456789abcdef.js"
    printf 'wasm' > "${work}/empty/games3d/games3d_web_bg.0123456789abcdef.wasm"
    printf 'export default 0;\n' > "${work}/empty/dracula3d/dracula3d_boot.0123456789abcdef.js"
    printf 'wasm' > "${work}/empty/dracula3d/dracula3d_web_bg.0123456789abcdef.wasm"
    printf 'export default 0;\n' > "${work}/empty/gamestudio/gamestudio_boot.0123456789abcdef.js"
    printf 'wasm' > "${work}/empty/gamestudio/gamestudio_web_bg.0123456789abcdef.wasm"
    printf 'APR1' > "${work}/empty/apr/ols-regression.apr"
    printf 'APR1' > "${work}/empty/games-apr/game-hunter.apr"
    if ! must_fail validate_public_dir "${work}/empty"; then
        die "self-test failed: vacuous build accepted"
    fi
    # 5. Pre-deploy and post-deploy gates fail closed on known-bad inputs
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
    # 6. Dry-run succeeds on valid >= 100 HTML fixture with zero AWS calls
    local i=1
    while [ "${i}" -le 105 ]; do
        printf '<!DOCTYPE html><html></html>\n' > "${work}/empty/p${i}.html"
        i=$((i + 1))
    done
    DRY_RUN=1 deploy_site "${work}/empty" >/dev/null
    rm -rf -- "${work:?}"
    TMP_WORK=""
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
