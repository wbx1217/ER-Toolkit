# /// script
# requires-python = ">=3.11"
# dependencies = ["unicorn==2.1.4"]
# ///
"""Offline Elden Ring 2.7.2.0 rate study. Only synthetic objects in a CPU emulator."""
import csv
import hashlib
import json
import math
import sys
from functools import lru_cache
from pathlib import Path
from struct import pack, unpack

from unicorn import Uc, UC_ARCH_X86, UC_MODE_64, UC_PROT_EXEC, UC_PROT_READ, UC_PROT_WRITE
from unicorn.x86_const import (
    UC_X86_REG_RSP, UC_X86_REG_RCX, UC_X86_REG_RDX, UC_X86_REG_R8,
    UC_X86_REG_R9, UC_X86_REG_RIP,
)

DIGEST = "f9118fea2cfd8fa3901e8060bfadb1552cb2471771ded8a5b662c4e298ffb328"
# HUD order to engine physical type, followed by the four elemental slots.
TYPES = (3, 0, 1, 2)
IDENTITY = (1.0,) * 8
STACK, NPC, EFFECT, HIT, OUT = 0x10008008, 0x10010000, 0x10011000, 0x10024000, 0x10025000


class Study:
    def __init__(self, path):
        image = Path(path).read_bytes()
        if hashlib.sha256(image).hexdigest() != DIGEST:
            raise ValueError("Unrecognized game build. Refusing to interpret offsets.")
        self.cpu = Uc(UC_ARCH_X86, UC_MODE_64)
        # Only map the pages needed by these three routines and their helpers.
        for page in (0x68A000, 0x4F6000, 0x4FF000, 0x501000, 0xD53000, 0x32A3000, 0x32A4000):
            data = page >= 0x32A3000
            pos = page - (5632 if data else 2560)
            self.cpu.mem_map(page, 4096, UC_PROT_READ if data else UC_PROT_READ | UC_PROT_EXEC)
            self.cpu.mem_write(page, image[pos:pos+4096])
        self.cpu.mem_map(0x10000000, 0x30000, UC_PROT_READ | UC_PROT_WRITE)
        self.put(STACK, "Q", 0x10000000)
        self.put(NPC, "QII", NPC + 0x100, 0, 7)


    def put(self, addr, fmt, *values):
        self.cpu.mem_write(addr, pack("<" + fmt, *values))

    def run(self, routine, *args):
        regs = (UC_X86_REG_RCX, UC_X86_REG_RDX, UC_X86_REG_R8, UC_X86_REG_R9)
        self.cpu.reg_write(UC_X86_REG_RSP, STACK)
        for reg, value in zip(regs, args):
            self.cpu.reg_write(reg, value)
        self.cpu.mem_write(OUT, bytes([0xff]) * 96)
        self.cpu.emu_start(routine, 0x10000000, count=50000)
        if self.cpu.reg_read(UC_X86_REG_RIP) != 0x10000000:
            raise RuntimeError("emulation did not return")

    def read(self, index):
        return unpack("<5f", self.cpu.mem_read(OUT + 32 * index, 20))

    @lru_cache(None)
    def base(self, rates):
        self.put(NPC + 0x100 + 0x1a4, "8f", *rates)
        result = []
        for kind in TYPES:
            self.run(0x68ae70, OUT, NPC, kind, 1)
            result.append(self.read(0)[0])
        return (*result, *self.read(0)[1:])

    @lru_cache(None)
    def buffs(self, effects, group=0, hit_group=0, flags=0, correction=1.0, weapon=0):
        if len(effects) > 16:
            raise ValueError("incomplete study sample")
        self.put(EFFECT + 8, "Q", EFFECT + 0x1000 if effects else 0)
        for i, (state, rates) in enumerate(effects):
            node = EFFECT + 0x1000 + i * 0x1000
            row = node + 0x100
            self.put(node, "Q", row)
            self.put(node + 0x30, "Q", node + 0x1000 if i+1 < len(effects) else 0)
            self.put(node + 0x60, "I", flags)
            self.put(row + 0x1c, "7f", *rates[1:4], rates[0], *rates[4:7])
            self.put(row + 0x1d0, "f", rates[7])
            change = weapon[i] if isinstance(weapon, tuple) else weapon
            self.put(row + 0x156, "HB", state, change)
            self.put(row + 0x274, "5f", *([correction] * 5))
            self.put(row + 0x351, "B", group)
        self.run(0x4f66b0, EFFECT, OUT)
        v = unpack("<8f", self.cpu.mem_read(OUT, 32))
        panel = (v[3], *v[:3], *v[4:])
        self.put(HIT + 0x208, "I", hit_group)
        groups = [[], [], []]
        for kind in TYPES:
            self.put(STACK + 0x28, "Q", HIT)
            self.put(HIT + 0x25, "B", kind)
            self.run(0x4f6290, EFFECT, OUT, OUT + 32, OUT + 64)
            for i, values in enumerate(groups):
                values.append(self.read(i)[0])
        return panel, tuple((*values, *self.read(i)[1:]) for i, values in enumerate(groups))


def check(s):
    v = tuple(i / 8 for i in range(1, 9))
    assert s.base(v) == v
    for i, state in enumerate((260, 110, 434)):
        panel, groups = s.buffs(((state, v),))
        assert panel == groups[i] == v
        assert all(g == IDENTITY for j, g in enumerate(groups) if j != i)
    sample = ((0, v),)
    assert s.buffs(sample, group=2)[1][0] == IDENTITY
    assert s.buffs(sample, group=2, hit_group=2) == (IDENTITY, (v, IDENTITY, IDENTITY))
    assert s.buffs(sample, flags=1) == (IDENTITY, (IDENTITY,) * 3)
    assert s.buffs(sample, correction=2) == (tuple(x*2 for x in v), (v, IDENTITY, IDENTITY))
    assert s.buffs(sample, weapon=3)[0] == v
    assert s.buffs(((0, IDENTITY),) * 15 + sample) == (v, (v, IDENTITY, IDENTITY))
    assert s.buffs(((335, v),)) == (IDENTITY, (IDENTITY,) * 3)
    print("Channel order, grouping, part selection, flags, corrections and state checks passed")


# Historical 1.10 defaults for only the effects observed in this recording.
WEAPON_CHANGE = {31: 0, 50: 0, 52: 0, 3141: 3, 500360: 3, 4010: 0, 4600: 0, 4601: 0}


def replay(s, path):
    total = 0
    errors = [0., 0.]
    mismatches = [0, 0]
    with open(path, encoding="utf-8-sig") as f:
        reader = csv.reader(f, delimiter="\t")
        assert next(reader)[16] == "id:state:rates"
        for c in reader:
            if int(c[3]) <= 0 or c[10] != "false" or c[7] != c[8]:
                continue
            effects = []
            changes = []
            for item in filter(None, c[16].split("|")):
                effect, state, rates = item.split(":")
                changes.append(WEAPON_CHANGE[int(effect)])
                effects.append((int(state), tuple(json.loads(rates))))
            assert len(effects) == int(c[9])
            base = s.base(tuple(json.loads(c[14])))
            panel, groups = s.buffs(tuple(effects), weapon=tuple(changes))
            actual = json.loads(c[15])
            assert len(actual) == len(base) == 8
            for i, candidate in enumerate((panel, tuple(a*b*d for a,b,d in zip(*groups)))):
                diffs = [abs(x*y-z) for x,y,z in zip(base, candidate, actual)]
                assert len(diffs) == 8 and all(map(math.isfinite, diffs))
                err = max(diffs)
                errors[i] = max(errors[i], err)
                mismatches[i] += int(err > 1e-5)
            total += 1
    assert total > 0
    print("samples", total, "panel / hit groups mismatches", mismatches, "max errors", errors)


if __name__ == "__main__":
    study = Study(sys.argv[1])
    check(study)
    if len(sys.argv) > 2:
        replay(study, sys.argv[2])


