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

| Date | (a) merge to live, min | (b) items live 24 h | (c) gate wall, min | (d) deploys per success | Ticket | PR | Expected to move | Value after |
|---|---|---|---|---|---|---|---|---|
| 2026-12-10 | not measured (main is two merges ahead of live, #136 and #137) | not measured | 9 min 47 s (run 48624780511, created 19:09:35Z, updated 19:19:22Z) | not measured (last run was cut off; fails on load, #139) | none (baseline) | #196 | none (baseline) | n/a |
