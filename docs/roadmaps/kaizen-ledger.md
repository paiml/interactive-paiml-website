# Kaizen ledger

Part of #141. Rule defined in RM-09 (#150).

## The rule

Run once per deploy cycle, at least once a day.

1. **Measure** four numbers:
   - (a) minutes from the newest merge on main to that commit being live (`api/v1/build.json`, RM-07);
   - (b) catalog items that went live in the last 24 h;
   - (c) wall time of the newest green `gate` run on main;
   - (d) deploy attempts per successful deploy, with the timing line from RM-08.
2. **Pick one**: the largest delay or the most frequent failure in those numbers.
3. **File one small ticket** for it (one file or one narrow path, testable acceptance, `Part of #61`).
4. **Fix it** in one PR through the normal gate.
5. **Re-measure** and append one row: date, the four numbers, the ticket, the PR, the number that was expected to move, and its value after.

Owner: the session that runs this roadmap and its workers. It also runs the deploy (#68) and writes the row. The row is written in the fix PR itself, so there is one ledger PR per cycle and no conflict. A cycle with no row is itself a defect to file.

Use `not measured` for any number that could not be read. Do not estimate it.

## Ledger

| Date | (a) merge to live, min | (b) items live 24 h | (c) run wall, min | (d) deploys per success | Ticket | PR | Expected to move | Value after |
|---|---|---|---|---|---|---|---|---|
| 2026-12-10 | not measured: /api/v1/build.json not deployed yet; #141 recorded live 0090ac1; re-measure after the first deploy that ships build.json | not measured | 9 min 47 s (run 48624780511, whole run created 19:09:35Z to updated 19:19:22Z; job `gate` itself ran about 7 s) | not measured: #139 was closed as fixed by #191 (18:13:47Z) and the next main gate run (48613698430, 18:13:49Z) succeeded | none (baseline) | #196 | none (baseline) | n/a |
