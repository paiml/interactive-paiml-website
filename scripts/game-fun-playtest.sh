#!/usr/bin/env bash
# game-fun-playtest.sh -- Launch chrome-headless-shell + CDP playtester across all games.
set -euo pipefail

SELF_PATH="$0"
if [[ "${SELF_PATH}" == */* ]]; then
    SELF_DIR="${SELF_PATH%/*}"
else
    SELF_DIR='.'
fi
ORIG_PWD="${PWD}"
cd "${SELF_DIR}" || exit 1
SCRIPT_DIR="${PWD}"
cd "${ORIG_PWD}" || exit 1
ROOT_DIR="${SCRIPT_DIR%/*}"
CDP_PY="${SCRIPT_DIR}/game_fun_cdp.py"
CHROME_BIN="${CHROME_BIN:-/usr/local/bin/chrome-headless-shell}"
DEFAULT_PUBLIC="${ROOT_DIR}/site/public"
TMP_WORK=''

cleanup() {
    if [[ -n "${TMP_WORK}" && -e "${TMP_WORK}" ]]; then
        rm -rf -- "${TMP_WORK:?}"
    fi
}
trap cleanup EXIT

die() {
    local msg="$1"
    printf 'game-fun-playtest: %s\n' "${msg}" >&2
    exit 1
}

require_bin() {
    local bin_path="$1"
    local resolved=''
    if [[ -x "${bin_path}" ]]; then
        return 0
    fi
    resolved="$(command -v "${bin_path}" 2>/dev/null || true)"
    if [[ -n "${resolved}" ]]; then
        return 0
    fi
    printf 'game-fun-playtest: required executable missing: %s\n' "${bin_path}" >&2
    return 1
}

check_prereqs() {
    local chrome="$1"
    local cdp_script="$2"
    require_bin python3 || return 1
    require_bin "${chrome}" || return 1
    if [[ ! -f "${cdp_script}" ]]; then
        printf 'game-fun-playtest: missing CDP driver: %s\n' "${cdp_script}" >&2
        return 1
    fi
}

run_self_test() {
    local work rc
    work="$(mktemp -d)"
    TMP_WORK="${work}"

    set +e
    require_bin '/nonexistent/chrome-headless-shell-xyz' 2>/dev/null
    rc=$?
    set -e
    [[ "${rc}" -ne 0 ]] || die 'self-test failed: nonexistent executable accepted'

    set +e
    check_prereqs "${CHROME_BIN}" "${work}/missing_cdp.py" 2>/dev/null
    rc=$?
    set -e
    [[ "${rc}" -ne 0 ]] || die 'self-test failed: missing CDP driver accepted'

    set +e
    python3 "${CDP_PY}" --public-dir "${work}/no_public" --out-dir "${work}/out" 2>/dev/null
    rc=$?
    set -e
    [[ "${rc}" -ne 0 ]] || die 'self-test failed: missing public dir accepted'

    mkdir -p "${work}/empty_public"
    set +e
    python3 "${CDP_PY}" --public-dir "${work}/empty_public" --out-dir "${work}/out" --games '' --chrome-bin "${CHROME_BIN}" 2>/dev/null
    rc=$?
    set -e
    [[ "${rc}" -ne 0 ]] || die 'self-test failed: empty public dir accepted'

    python3 "${CDP_PY}" --self-test

    rm -rf -- "${work:?}"
    TMP_WORK=''
    printf 'game-fun-playtest: self-test PASS\n'
}

usage() {
    printf '%s\n' \
        'Usage: game-fun-playtest.sh [--self-test | --url BASE_URL | --public-dir DIR] [--out-dir DIR] [--games SLUG1,SLUG2]'
}

main() {
    local mode='public'
    local base_url=''
    local public_dir="${DEFAULT_PUBLIC}"
    local out_dir=''
    local games_arg=''
    local opt=''

    while [[ $# -gt 0 ]]; do
        opt="$1"
        case "${opt}" in
            --self-test)
                run_self_test
                return 0
                ;;
            --url)
                [[ $# -ge 2 ]] || die 'missing argument for --url'
                mode='url'
                base_url="$2"
                shift 2
                ;;
            --public-dir)
                [[ $# -ge 2 ]] || die 'missing argument for --public-dir'
                mode='public'
                public_dir="$2"
                shift 2
                ;;
            --out-dir)
                [[ $# -ge 2 ]] || die 'missing argument for --out-dir'
                out_dir="$2"
                shift 2
                ;;
            --games)
                [[ $# -ge 2 ]] || die 'missing argument for --games'
                games_arg="$2"
                shift 2
                ;;
            --help|-h)
                usage
                return 0
                ;;
            *)
                die "unknown option: ${opt}"
                ;;
        esac
    done

    check_prereqs "${CHROME_BIN}" "${CDP_PY}" || exit 1

    if [[ -z "${out_dir}" ]]; then
        out_dir="$(mktemp -d)"
        TMP_WORK="${out_dir}"
    else
        mkdir -p "${out_dir}"
    fi

    if [[ "${mode}" == 'url' ]]; then
        python3 "${CDP_PY}" \
            --base-url "${base_url}" \
            --out-dir "${out_dir}" \
            --chrome-bin "${CHROME_BIN}" \
            --games "${games_arg}"
    else
        [[ -d "${public_dir}" ]] || die "missing public directory: ${public_dir}"
        python3 "${CDP_PY}" \
            --public-dir "${public_dir}" \
            --out-dir "${out_dir}" \
            --chrome-bin "${CHROME_BIN}" \
            --games "${games_arg}"
    fi
}

main "$@"
