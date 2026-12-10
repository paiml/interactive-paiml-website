#!/usr/bin/env bash
# pr-receipt-gate.sh <pr-number> <head-sha> | --self-test
# Passes only with two counted PASS receipts at the PR head: comments with a fenced
# ```receipt block (head_sha, lane, verdict, author_model). A receipt counts if its head is
# the PR head, verdict PASS, lane != author_model, and its comment author is not the PR author.
# Needs two distinct lanes and two distinct comment logins. Read errors, a partial comment
# list (>100 comments) or a moved head fail closed.
set -euo pipefail

EVAL_JQ='
def kv: split("\n") | [ .[] | capture("^\\s*(?<k>[a-z_]+)\\s*:\\s*(?<v>\\S+)\\s*$")? ]
  | map({key: .k, value: .v}) | from_entries;
def receipts($pr): [ $pr.comments.nodes[] | (.body // "") as $b
  | [ $b | match("(?s)\\x60\\x60\\x60receipt\\s*\\n(.*?)\\x60\\x60\\x60"; "g") | .captures[0].string ] as $blocks
  | select(($blocks | length) > 0) | ($blocks[0] | kv) as $r
  | { login: (.author.login // ""), head_sha: ($r.head_sha // ""), lane: ($r.lane // ""),
      verdict: ($r.verdict // ""), author_model: ($r.author_model // "") } ];
.data.repository.pullRequest as $pr
| if $pr == null then error("no pull request in the GraphQL response") else . end
| if $pr.headRefOid != $head then error("PR head moved: GraphQL reports \($pr.headRefOid)") else . end
| if $pr.comments.pageInfo.hasNextPage then error("more than one page of comments") else . end
| [ receipts($pr)[] | select(.head_sha == $head and .verdict == "PASS" and .login != ""
    and .login != ($pr.author.login // "") and .lane != "" and .author_model != "" and .lane != .author_model) ] as $v
| { pass: (($v | length) >= 2 and ([$v[].lane] | unique | length) >= 2 and ([$v[].login] | unique | length) >= 2),
    valid: ($v | length), lanes: ([$v[].lane] | unique | length), logins: ([$v[].login] | unique | length) }
'

QUERY='query($owner: String!, $name: String!, $number: Int!) {
  repository(owner: $owner, name: $name) { pullRequest(number: $number) {
    author { login } headRefOid comments(first: 100) { pageInfo { hasNextPage } nodes { author { login } body } } } } }'

die() {
    printf 'pr-receipt-gate: %s\n' "$1" >&2
    exit 1
}

# evaluate <head-sha>: GraphQL JSON on stdin; prints {pass,valid,lanes,logins} or fails.
evaluate() {
    jq -ce --arg head "$1" "${EVAL_JQ}"
}

# build_page <pr-author> <head-sha> <has-next-page> [comment-json...]
build_page() {
    local author="$1" head="$2" more="$3"
    shift 3
    printf '%s\n' "$@" | jq -s -c --arg a "${author}" --arg h "${head}" --argjson m "${more}" \
        '{data: {repository: {pullRequest: {author: {login: $a}, headRefOid: $h, comments: {pageInfo: {hasNextPage: $m}, nodes: .}}}}}'
}

# comment <login> <body>
comment() {
    jq -cn --arg l "$1" --arg b "$2" '{author: {login: $l}, body: $b}'
}

# receipt_body <head-sha> <lane> <verdict> [author-model]: omit author-model to plant a partial receipt.
receipt_body() {
    local fence model=""
    fence="$(printf '\x60\x60\x60')"
    if [ -n "${4:-}" ]; then model="author_model: $4"$'\n'; fi
    printf '%sreceipt\nhead_sha: %s\nlane: %s\nverdict: %s\n%s%s' "${fence}" "$1" "$2" "$3" "${model}" "${fence}"
}

self_test() {
    local head_ok="1111111111111111111111111111111111111111"
    local head_old="2222222222222222222222222222222222222222"
    local cases=0 failures=0

    # expect_case <name> <want-pass> <want-valid> <json-input>
    expect_case() {
        local out got_p got_v
        cases=$((cases + 1))
        if out="$(printf '%s' "$4" | evaluate "${head_ok}")"; then
            got_p="$(jq -r '.pass' <<< "${out}")"
            got_v="$(jq -r '.valid' <<< "${out}")"
        else
            got_p="error"
            got_v="error"
        fi
        if [ "${got_p}" = "$2" ] && [ "${got_v}" = "$3" ]; then
            printf 'ok    %s (pass=%s valid=%s)\n' "$1" "${got_p}" "${got_v}"
        else
            printf 'FAIL  %s: want pass=%s valid=%s, got pass=%s valid=%s\n' "$1" "$2" "$3" "${got_p}" "${got_v}" >&2
            failures=$((failures + 1))
        fi
    }

    local r_a r_b
    r_a="$(receipt_body "${head_ok}" lane-a PASS author-model)"
    r_b="$(receipt_body "${head_ok}" lane-b PASS author-model)"

    expect_case "no receipt" false 0 "$(build_page pr-author "${head_ok}" false)"
    expect_case "one receipt" false 1 "$(build_page pr-author "${head_ok}" false "$(comment rev-one "${r_a}")")"
    expect_case "two receipts, same lane" false 2 "$(build_page pr-author "${head_ok}" false \
        "$(comment rev-one "${r_a}")" "$(comment rev-two "$(receipt_body "${head_ok}" lane-a PASS author-model)")")"
    expect_case "two receipts, same login" false 2 "$(build_page pr-author "${head_ok}" false \
        "$(comment rev-one "${r_a}")" "$(comment rev-one "${r_b}")")"
    expect_case "receipt for an older sha" false 1 "$(build_page pr-author "${head_ok}" false \
        "$(comment rev-one "${r_a}")" "$(comment rev-two "$(receipt_body "${head_old}" lane-b PASS author-model)")")"
    expect_case "lane equal to author model" false 1 "$(build_page pr-author "${head_ok}" false \
        "$(comment rev-one "$(receipt_body "${head_ok}" author-model PASS author-model)")" "$(comment rev-two "${r_b}")")"
    expect_case "receipt by the PR author" false 1 "$(build_page pr-author "${head_ok}" false \
        "$(comment pr-author "${r_a}")" "$(comment rev-two "${r_b}")")"
    expect_case "verdict FAIL is not counted" false 1 "$(build_page pr-author "${head_ok}" false \
        "$(comment rev-one "$(receipt_body "${head_ok}" lane-a FAIL author-model)")" "$(comment rev-two "${r_b}")")"
    expect_case "receipt without author_model is not counted" false 1 "$(build_page pr-author "${head_ok}" false \
        "$(comment rev-one "$(receipt_body "${head_ok}" lane-a PASS)")" "$(comment rev-two "${r_b}")")"
    expect_case "two valid receipts pass" true 2 "$(build_page pr-author "${head_ok}" false \
        "$(comment rev-one "${r_a}")" "$(comment rev-two "${r_b}")")"
    expect_case "two valid receipts plus a plain comment pass" true 2 "$(build_page pr-author "${head_ok}" false \
        "$(comment rev-one "${r_a}")" "$(comment rev-two "${r_b}")" "$(comment rev-three 'LGTM')")"
    expect_case "GraphQL error fails closed" error error "not json"
    expect_case "partial comment list fails closed" error error "$(build_page pr-author "${head_ok}" true \
        "$(comment rev-one "${r_a}")" "$(comment rev-two "${r_b}")")"
    expect_case "head moved fails closed" error error "$(build_page pr-author "${head_old}" false \
        "$(comment rev-one "${r_a}")" "$(comment rev-two "${r_b}")")"

    printf 'self-test: %d cases, %d failed\n' "${cases}" "${failures}"
    test "${failures}" -eq 0
}

main() {
    if [ "${1:-}" = "--self-test" ]; then
        self_test
        return
    fi
    [ "$#" -eq 2 ] || die "usage: $0 <pr-number> <head-sha> | --self-test"
    local pr="$1" head="$2" repo owner name json out
    case "${pr}" in ''|*[!0-9]*) die "pr number is not numeric" ;; esac
    [ "${#head}" -eq 40 ] || die "head sha must be 40 lowercase hex characters"
    case "${head}" in *[!0-9a-f]*) die "head sha must be 40 lowercase hex characters" ;; esac
    repo="${GITHUB_REPOSITORY:-}"
    [ -n "${repo}" ] || die "GITHUB_REPOSITORY is not set"
    owner="${repo%%/*}"
    name="${repo#*/}"
    json="$(gh api graphql -F owner="${owner}" -F name="${name}" -F number="${pr}" -f query="${QUERY}")" || {
        die "GraphQL fetch of PR #${pr} failed: check fails closed"
    }
    out="$(printf '%s' "${json}" | evaluate "${head}")" || die "could not evaluate the receipts of PR #${pr}: check fails closed"
    printf 'pr-receipt-gate: PR #%s head %s: %s\n' "${pr}" "${head}" "${out}"
    jq -e '.pass' <<< "${out}" > /dev/null || die "PR #${pr}: fewer than two non-author PASS receipts at this head"
    printf 'pr-receipt-gate: PASS\n'
}

main "$@"
