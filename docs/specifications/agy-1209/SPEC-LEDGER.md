# SPEC-LEDGER: agy-1209 plans and specs

Checked on 2026-12-09 (17:31Z) against git and GitHub, not from memory.

The nine files in this folder are copied unedited, under their original file names, from the
session folder where they were written. Until this PR they were in no repo. Each one is
byte-identical to its source (sha256 compared after the copy).

Status values: **done** (merged PR and commit), **in progress** (what is merged, what is open,
and the ticket for the rest), **not started** (ticket), **dropped** (needs a ruling from Noah;
nothing here is dropped).

PR numbers without a repo name are in this repo. `aprender#N` is `paiml/aprender`.

| File | Id | Status | Evidence | Remaining work, branch and ticket |
|---|---|---|---|---|
| `apr-model-studio-v2-plan.md` | APR-MODEL-STUDIO v2 | done | #30 merged `9123a80396` | None found. Judged from the PR; each plan item was not re-run. |
| `game-studio-001-plan.md` | GAME-STUDIO-001 | done | #14 merged `3b320bd3c7` | None found. |
| `aprender-simulate-yaml-plan.md` | aprender-simulate-yaml | in progress | aprender#8112 (PR 1, core) closed unmerged; aprender#8116 (PR 2, wasm) open | Branches `feat/aprender-simulate-yaml`, `feat/aprender-simulate-yaml-wasm` in aprender. PR 1 must land again. Ticket #85. |
| `apr-map-001-site-plan.md` | APR-MAP-001 | in progress | #27 merged `ba02b1df66`; aprender#8118 merged `dad85d434b` (MAP-9 fixes) | MAP-9 closing receipt not found. Ticket #85. |
| `apr-notebooks-001-spec.md` | APR-NOTEBOOKS-001 | in progress | #33 merged `1664110f4c` (PR 1); #35 merged `c375e65c34` (PR 2) | PR 3 (display-list and resize wiring, deploy) not found. Ticket #85. |
| `apr-share-verify-001-plan.md` | APR-SHARE-VERIFY-001 | in progress | aprender#8083 open; aprender#8091 closed unmerged; nothing merged | Branch `feat/apr-share-verify-001` in aprender. Ticket aprender#8083. |
| `carbon-wave1-wasm-plan.md` | CARBON wave 1 | in progress | #4 merged `a487fdd98`; #5 merged `73e9921`; two follow-up PRs merged on the noahgift.com site repo | Wave 2 (Rocket, Fluid, Swarm) not confirmed. Wave 3 is deferred by the plan itself. Ticket #85. |
| `hourly-100-factory-plan.md` | HOURLY-100-FACTORY-001 | in progress | #25 merged `ba3e5180cb` (H01-H10); #20 closed unmerged | H11, H12 and the hourly factory job not found. Ticket #85. |
| `interactive-paiml-rebuild-plan.md` | interactive-paiml rebuild | in progress | Site is live; #10, #12, #13, #21, #23, #25, #57 merged | `/models/` count, `marketing-queue/` and `solutions/` not verified. Ticket #85. |

Totals for this folder: done 2, in progress 7, not started 0, dropped 0.

Other plans and specs from the same sessions are kept outside this repo, with their own ledger.
