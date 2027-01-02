// Replay a sanitized HUD trace. No connection to a game or to the hook.
const fs = require("node:fs");
const assert = require("node:assert/strict");
const path = require("node:path");
const file = process.argv[2] || path.join(__dirname, "../docs/test-fixtures/hud-rates.tsv");
const groups = new Map();
for (const line of fs.readFileSync(file, "utf8").trim().split(/\r?\n/).slice(1)) {
    const [group, elapsed, rates] = line.split("\t");
    const rows = groups.get(group) || [];
    const ms = Number(elapsed);
    assert(Number.isInteger(ms) && (rows.length ? ms > rows.at(-1).ms : ms === 0));
    if (rates !== "end") {
        const values = rates.split(",").map(Number);
        assert(values.length === 8 && values.every(Number.isFinite));
    }
    rows.push({ms, rates});
    groups.set(group, rows);
}
assert(groups.size);
for (const [group, rows] of groups) {
    assert(rows.length >= 2 && rows.at(-1).rates === "end");
    const states = rows.slice(0,-1);
    const duration = rows.at(-1).ms;
    const widths = states.map(({ms}, i) => rows[i+1].ms - ms);
    console.log(group, {duration, changes: states.length-1, shortestMs: Math.min(...widths)});
    // First value is immediate. All integer timer phases are equally weighted.
    // Average over exact intervals, counting a stale value only until it matches again.
    for (const period of [100, 200, 500, 1000]) {
        let stale = 0, skipped = 0;
        for (let phase=1; phase<=period; phase++) {
            let next=phase, cached=states[0].rates;
            for (const [i, {ms, rates}] of states.entries()) {
                const end=rows[i+1].ms;
                if (cached!==rates) {
                    stale+=Math.min(next,end)-ms;
                    if (next>=end) skipped++;
                }
                if (next<end) {
                    cached=rates;
                    next+=Math.ceil((end-next)/period)*period;
                }
            }
        }
        console.log(period+"ms", "stale="+(100*stale/period/duration).toFixed(2)+"%", "missed intervals="+(skipped/period).toFixed(2));
    }
}
