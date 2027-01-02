// Analyze the opt-in hook study TSV offline. No process handles or game writes.
const fs = require("node:fs");
const assert = require("node:assert/strict");

function rates(text) {
    const a = JSON.parse(text);
    assert(Array.isArray(a) && a.length === 8 && a.every(Number.isFinite));
    return a;
}

// Both clocks start at hook bootstrap. Require an actual animation transition;
// never attribute a stale or missing parry trace to an effect onset.
function readMotions(csv) {
    return csv.split(/\r?\n/).slice(1).map(row => row.split(","))
        .filter(c => c[11] === "frame")
        .map(c => ({ ms: +c[1], player: +c[2], forced: c[6] === "true",
            enemy: Number(c[8].match(/^Some\((\d+)\)$/)?.[1]), dropped: +c[10] }));
}

function nearMotion(frames, ms) {
    const out = [];
    for (let i = 1; i < frames.length; i++) {
        const a = frames[i-1], b = frames[i];
        if (b.ms > ms + 20) break;
        if (b.ms < ms - 120 || b.ms - a.ms > 60 || b.dropped !== a.dropped ||
            !Number.isFinite(a.enemy) || !Number.isFinite(b.enemy) || a.enemy === b.enemy) continue;
        out.push({deltaMs: Math.round(b.ms-ms), player:b.player, forced:b.forced,
            from:a.enemy, to:b.enemy});
    }
    return out;
}

function summarize(text, frames = []) {
    const [header, ...lines] = text.trimEnd().split(/\r?\n/);
    assert.equal(header.split("\t").length, 17);
    assert(header.endsWith("id:state:rates"));
    const counts = { valid: 0, excluded: 0, dropped: 0, nodes: 0, nonneutral: 0,
        rainOnly: 0, wetOnly: 0, both: 0, state434: 0, flagged434: 0,
        counterAnd434: 0, frostAnd434: 0, equalCountReplacement: 0 };
    const times = [], transitions = [], onsets = [];
    const byId = {}, histogram = {};
    let formulaDifferences = 0;
    let last;
    for (const line of lines) {
        const columns = line.split("\t");
        // The last field is empty if all rows are neutral.
        if (columns.length === 16 && columns[9] === "0") columns.push("");
        assert.equal(columns.length, 17);
        const [us, segment, npc, hp, stance, maxStance, frost, visited, readable, relevant,
            limit, dropped, ns, flag, base, computed, data] = columns;
        counts.dropped = Math.max(counts.dropped, +dropped);
        if (limit !== "false" || +readable !== +visited || +hp <= 0) {
            counts.excluded++;
            last = undefined;
            continue;
        }
        const effects = data.split("|").filter(Boolean).map(item => {
            const [id, state, v] = item.split(":");
            return { id: +id, state: +state, v: rates(v) };
        });
        assert.equal(effects.length, +relevant);
        counts.valid++;
        counts.nodes += +visited;
        counts.nonneutral += effects.length;
        times.push(+ns);
        const ids = effects.map(e => e.id).sort((a,b)=>a-b);
        for (const id of new Set(ids)) byId[id] = (byId[id] ?? 0) + 1;
        histogram[effects.length] = (histogram[effects.length] ?? 0) + 1;
        const rain = [4600,4601,4602].some(id => ids.includes(id)), wet = ids.includes(4010);
        // Reproduce the hook's sanitizer and f32 rounding. A match validates the
        // recorded inputs and calculation, not the independent game damage result.
        const clean = v => v >= 0 && v <= 10 ? Math.fround(v) : 1;
        const expected = rates(base).map(clean);
        for (const effect of effects) effect.v.forEach((v, i) => {
            const factor = clean(v);
            if (Math.abs(factor - 1) > 1e-4) expected[i] = Math.fround(expected[i]*factor);
        });
        const actual = rates(computed);
        if (expected.some((v,i) => Math.abs(v - actual[i]) > 1e-5)) formulaDifferences++;
        if (rain || wet) counts[rain && wet ? "both" : rain ? "rainOnly" : "wetOnly"]++;
        const broken = effects.some(e => e.state === 434);
        const counter = ids.includes(31) || ids.includes(45);
        if (broken) {
            counts.state434++;
            if (flag === "true") counts.flagged434++;
            if (counter) counts.counterAnd434++;
            if (effects.some(e=>e.state === 260)) counts.frostAnd434++;
        }
        const identity = [segment,npc,dropped].join("/");
        const key = [ids.join(","),computed,flag,+stance <= 0,base].join("/");
        if (last?.identity === identity && broken && !last.broken) {
            onsets.push({ms:+us/1000,segment,npc,ids,previousHp:last.hp,hp:+hp,
                previousStance:last.stance,stance:+stance,maxStance:+maxStance,
                motions:nearMotion(frames,+us/1000)});
        }
        if (last?.identity === identity && last.visited === visited && last.ids !== ids.join(",")) {
            counts.equalCountReplacement++;
        }
        if (last?.identity !== identity || last.key !== key) {
            const values = rates(computed), original = rates(base);
            const ratio = i => original[i] ? +(values[i] / original[i]).toFixed(4) : null;
            transitions.push({ms: +us/1000, segment, npc, hp:+hp, stance:+stance, maxStance:+maxStance,
                flag, frostRemaining:+frost, ids, state434:broken,
                relative: {standard:ratio(0), thrust:ratio(3), fire:ratio(5), lightning:ratio(6)}});
        }
        last = {identity,key,visited,ids:ids.join(","),broken,hp:+hp,stance:+stance};
    }
    times.sort((a,b)=>a-b);
    return { counts, byId, histogram, formulaDifferences, onsets, instrumentedP95Ns: times[Math.ceil(times.length * 0.95)-1] ?? null, transitions };
}

if (process.argv[2] === "--test") {
    const one = Array(8).fill(1);
    const mods = new Map([[31,[110,{3:1.3}]],[50,[434,Array(8).fill(1.2)]],
        [4010,[0,{5:0.9,6:1.1}]],[4600,[0,{5:0.9,6:1.1}]],[6700,[260,Array(8).fill(1.2)]]]);
    const header = Array(16).fill("field").concat("id:state:rates").join("\t");
    const lines = [[31],[31,50],[50],[6700],[4010],[4600],[4010,4600],[]].map((ids,i)=>{
        const values = one.slice();
        const data = ids.map(id=>{
            const [state,mod] = mods.get(id);
            const v = Object.assign(one.slice(),mod);
            v.forEach((x,j)=>values[j]*=x);
            return id+":"+state+":"+JSON.stringify(v)+"|";
        }).join("");
        return [50000*i,1,123,100,ids.includes(50)?0:40,40,100,ids.length,ids.length,
            ids.length,false,0,500,ids.includes(50),JSON.stringify(one),JSON.stringify(values),data].join("\t");
    });
    const {counts,transitions} = summarize([header,...lines].join("\n"));
    assert.equal(counts.valid,8);
    assert.equal(counts.counterAnd434,1);
    assert.equal(counts.flagged434,2);
    assert.equal(counts.equalCountReplacement,3);
    assert.equal(counts.both,1);
    assert.equal(transitions[1].relative.thrust,1.56);
    assert.equal(transitions[6].relative.fire,0.81);
    assert.equal(transitions[6].relative.lightning,1.21);
    const frame = {ms:90, player:692040040, enemy:3017, forced:true, dropped:0};
    const next = {...frame,ms:107,enemy:8500};
    assert.equal(nearMotion([frame,next],110)[0].deltaMs,-3);
    assert.deepEqual(nearMotion([frame,{...next,dropped:1}],110),[]);
    assert.equal(summarize([header,...lines].join("\n")).formulaDifferences,0);
    assert.equal(summarize([header,lines[4].replace("4010:0:","4601:0:")].join("\n")).counts.rainOnly,1);
    console.log("Synthetic timeline passed");
} else {
    const frames = process.argv[3] ? readMotions(fs.readFileSync(process.argv[3],"utf8")) : [];
    const result = summarize(fs.readFileSync(process.argv[2],"utf8"), frames);
    assert(result.counts.valid > 0,"No complete living target samples");
    console.log(JSON.stringify(result,null,2));
}
