---
epic: null
status: historical
vendors: []
# A ledger of copied files, not a specification. Marked historical so the spec front-matter check can read it.
---
# SPEC-LEDGER: agy-1209 plans and specs

Checked on 2026-12-10 (17:37Z) against git and GitHub, not from memory.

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
| `apr-notebooks-001-spec.md` | APR-NOTEBOOKS-001 | in progress | #33 merged `1664110f4c` (PR 1); #35 merged `c375e65c34` (PR 2); display-list and resize checks merged in #111 `63175be3a3` | PR 3 deploy of the notebooks not found. Ticket #85. |
| `apr-share-verify-001-plan.md` | APR-SHARE-VERIFY-001 | in progress | aprender#8083 open; aprender#8091 closed unmerged; nothing merged | Branch `feat/apr-share-verify-001` in aprender. Ticket aprender#8083. |
| `carbon-wave1-wasm-plan.md` | CARBON wave 1 | in progress | #4 merged `a487fdd98`; #5 merged `73e9921`; two follow-up PRs merged on the noahgift.com site repo | Wave 2 (Rocket, Fluid, Swarm) not confirmed. Wave 3 is deferred by the plan itself. Ticket #85. |
| `hourly-100-factory-plan.md` | HOURLY-100-FACTORY-001 | in progress | #25 merged `ba3e5180cb` (H01-H10); #98 merged `05d079dc5a` and #99 merged `1c1f55f2bc` (H11); #115 merged `d03c2ab565` (H12); #20 closed unmerged | Hourly factory job not found. Ticket #85. |
| `interactive-paiml-rebuild-plan.md` | interactive-paiml rebuild | in progress | Site is live; #10, #12, #13, #21, #23, #25, #57 merged | `/models/` count, `marketing-queue/` and `solutions/` not verified. Ticket #85. |

Totals for this folder: done 2, in progress 7, not started 0, dropped 0.

Other plans and specs from the same sessions are kept outside this repo, with their own ledger.

## Original bytes

On 2026-12-09 seven lines of front matter were added to the top of each copied file (owner ruling: add the header, leave the body unchanged), because the repository gate refuses a file under `docs/specifications/` without it. The body of each file is the original, byte for byte. To check one: `tail -n +8 <file> | sha256sum`.

| File | SHA-256 of the original |
|---|---|
| `aprender-simulate-yaml-plan.md` | `c5f7fb9e4ee7daacc930bf13b9b5397e0aa2447baa1bee62408cdb6ccb2fab8f` |
| `apr-map-001-site-plan.md` | `13397046ce0d76e4a893e70bfb8f00030d1a896eb7fa5d202f009461ccfeb905` |
| `apr-model-studio-v2-plan.md` | `a58d3e4467fb80e8235829dc779d4e0219facff47fcb7945a5fc1e9b6c4c1786` |
| `apr-notebooks-001-spec.md` | `f12044286d94a223878bdc90b6e93881a864705b7dc083c05321fe2742586e2c` |
| `apr-share-verify-001-plan.md` | `7685fbeee895d10a378ca77d981a5c3d2551f048c82b9237919ca13ac37b7765` |
| `carbon-wave1-wasm-plan.md` | `ace0ee75e60f1d8bd05ed62f1608af4015ff93f6312a2bdd22308fd9784a3c26` |
| `game-studio-001-plan.md` | `bb7c2423930ff4bda57a2d4ecb92633db5f837272d8dd1b63f91ca55f4dd8bda` |
| `hourly-100-factory-plan.md` | `9ee7c11d7cb12ce06b56965c94aca3f3b7a6b3e6cbf9fab2840426085f846b55` |
| `interactive-paiml-rebuild-plan.md` | `671132c2ce806304fc1d4d0cd6a4f5485b0ddcd23a3ad29d5686063de73f2353` |
