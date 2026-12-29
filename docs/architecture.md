# ER-Toolkit Architecture & Engine Safety Reference

Read this document when adding or modifying crates, IPC protocol types, cross-module seams, or `hook/` engine hooks.

## 1. Repository Topology (Split-Root)

Keep the **GUI Host** and the **Injected Hook DLL** in separate Cargo roots so `panic = "abort"` and `fromsoftware-rs` (`windows 0.61`) never collide with `panic = "unwind"` and `gpui-kit` (`windows 0.62`).

```text
ER-Toolkit/
├── Cargo.toml                  # Main workspace (panic="unwind", lto="fat", opt-level="z", strip=true)
│   ├── crates/er-protocol/     # #![forbid(unsafe_code)] IPC frames, FeatureId, FeatureValue, ActionCommand
│   ├── crates/er-trainer-core/ # Headless trainer core: IPC client, FeatureRegistry, hotkeys, SaveGuard seam
│   ├── crates/er-catalog/      # (Reserved) Read-only zstd-compressed EldenData / items / graces / bosses
│   ├── crates/er-modmgr/       # (Reserved) Lossless ME3 profile (toml_edit) & mod config orchestration
│   └── app/                    # Thin GPUI shell (gpui-kit = "1.2.0", default-features = false,
│                               #   features = ["gpui-pre", "component", "assets"])
│       └── src/{shell, panels/{trainer, saves, mods, compendium}}
├── hook/                       # Standalone Cargo root ([workspace], cdylib, panic="abort", lto="thin", opt-level="z", strip=true)
│   └── fromsoftware-rs pinned to rev = "8f76807d4bb5df9e71cedf35592a12cb11c7888c" (Ww2720 == 2.7.2.0)
└── docs/
    ├── architecture.md         # This file
    ├── ui-guidelines.md        # Approved visual tokens & gamer-friendly copy rules
    └── ui-prototypes/          # HTML prototypes reviewed before GPUI implementation
```

## 2. External Reuse

- **SaveVault:** Reuse `D:\ai-project\rust-project\ER-Save\gracevault-core` directly by `path` (single source of truth; do not copy its code).
- **Compendium:** Embed `wbx1217/EldenData`'s `src/data/enemies.json` compressed with `zstd` (lazy-decompressed only when the module is visible/opened).

## 3. State Ownership & Deep Module Rules

1. **Single owner per state:**
   - Game process RAM → `hook`
   - Trainer feature registry, active toggles, hotkeys, compound transactions → `er-trainer-core`
   - `.sl2` saves & SQLite backup vault → `gracevault-core` (accessed by trainer only via `SaveGuard` seam)
   - `eldenring.me3` & mod `.toml`/`.ini` files → `er-modmgr`
   - Static read-only datasets → `er-catalog`
   - UI theme, module visibility, Command Palette shell state → `app/shell`
2. **Protocol & unsafe isolation:** `er-protocol` enforces `#![forbid(unsafe_code)]`. All game offsets, raw pointers, VMTs, and `unsafe` live exclusively in `hook/`.
3. **Panel isolation:** `app/src/panels/*` MUST NEVER `use` each other. Cross-module coordination goes through narrow seam traits in headless core crates (`SaveGuard`, `TrainerTransport`, `ModProfileStore`, `CatalogIndex`).
4. **Data-driven controls:** Define every trainer capability once in `FeatureRegistry` using four primitives (`Toggle`, `Scalar`, `Action`, `Catalog`). Sidebar categories, search, hotkey bindings, persistence policy, and rollback all read from this single registry.
5. **True zero-cost module hiding:** Disabling/hiding a `ModuleId` removes its sidebar tab and search entries, skips background polling, and skips lazy decompression of its static catalog.
6. **Persistent vs temporary policy:** Never auto-reapply destructive/persistent actions (permanent Grace, Boss respawn, `ItemGib`, persistent stats) on app startup.

## 4. Runtime Stability & Engine Safety Details

- **Main-thread dispatch only:** Every engine call (`ItemGib`, `SetEventFlag`, `ApplySpEffect`, `Warp`, Param mutations) executes inside `CSTaskImp::run_recurring(..., CSTaskGroupIndex::FrameEnd)`. Never call non-thread-safe engine functions from `CreateRemoteThread` or the IPC thread.
- **Zero-overhead idle fast path:** `ConnectNamedPipe` blocks in the kernel (`PIPE_WAIT`, 0% CPU when UI is closed). The `FrameEnd` callback checks an `AtomicBool` (`Acquire`) before touching any mutex or game memory.
- **Transition Guard:** Verify `WorldChrMan::instance()` → `main_player.is_some()` and `GameDataMan::instance()` before any gameplay write; pause polling writes during title/loading/death transitions.
- **Declarative Continuous Invariant Rule (Prevent State Drift):** Whenever an engine transition (`WorldAreaTime::request_time`, loading screen, death, weapon swap, bonfire rest) can reset a memory field behind an active toggle, enforce the desired value continuously inside `apply_continuous_modifiers()` instead of relying on a one-shot write.
- **Signature/capability contract:** Check required RVAs/AOBs/singletons on startup; if a check fails, disable only the affected feature and surface the reason in UI. Never blind-write memory.
- **Symmetric rollback:** Wrap every temporary flag, `SpEffect` override, Param patch, and Code Cave in `RollbackManager`. Client disconnect, UI close, or crash triggers `RollbackAll` automatically.
- **Save safety:** Before persistent mutations (permanent Grace, Boss respawn, `ItemGib`, stats/blessings), invoke `SaveGuard::backup_before_mutation`. Filter illegal/cut-content item IDs by default.
- **Reload semantics:** Operations requiring map reload (Boss respawn, map unlock, certain EventFlags) declare an explicit `ReloadPolicy` (`None`, `InPlaceGrace`, `TargetCoords`) and trigger reload automatically through a deterministic state machine.
- **SpEffect scoping:** Prefer mutating per-entity `SpecialEffectEntry` timers on `PlayerIns` over patching shared `SpEffectParam` rows so enemies/NPCs are not buffed unintentionally.
- **ME3 config preservation:** Always edit `.me3` profiles via `toml_edit` to preserve comments and formatting.
- **Diagnostic logging:** Lightweight timestamped hook logs live at `%TEMP%\er_hook.log`.

## 5. Interface Contract Summary

- `er-protocol`: `FeatureId(u16)`, `FeatureValue::{Bool, Int, Float}`, `BlockWarpTarget`, `ActionCommand::{SetTime, AdvanceTimeHours, WarpCoords, WarpBlock, ItemGib, UnlockMap, UnlockGrace, ApplySpEffect, RemoveSpEffect, ResetEventFlags, RollbackAll}`, `TelemetrySnapshot`, `FeatureCapability`, `HookRequest::{Ping, GetCapabilities, GetTelemetry, QueryEventFlags, DumpBonfires, FetchLocalizedNames, SetFeature, RunAction}`, `HookResponse::{Pong, Capabilities, Telemetry, EventFlags, Bonfires, LocalizedNames, Ack, Error}`.
- `er-trainer-core`: `SaveGuard` (`RollingFileSaveAdapter` / `NoopSaveAdapter` / future `GraceVaultSaveAdapter`), `TrainerTransport` (`NamedPipeTransport`), `FeatureRegistry`, `TrainerService<T, S>`.
- `er-modmgr` (reserved): `ModKind`, `ApplyMode::{HotReloadOnSave, RestartGameRequired}`, `ModProfileStore`.
- `er-catalog` (reserved): `CatalogDomain::{Enemies, Items, Graces, Bosses, SpEffects}`, `CatalogIndex`.
- `app/shell`: `ModuleId::{Trainer, SaveVault, ModManager, Compendium}`, `Palette`, module visibility state.

## 6. Stage Progress

- **Stage 0 (Verified live in `eldenring.exe 2.7.2.0`):** `me3`-loaded `er_hook.dll`, Named Pipe + `FrameEnd` + `PlayerNoDead` + disconnect rollback + auto-reconnect.
- **Phase 1 (Compiled & unit-tested):** Split-root workspace, `er-protocol`, `er-trainer-core`, `AtomicBool` idle fast path, `RollbackManager`, combat/world/stats/time/coord ops, and **方案 B · 赐福工坊** GPUI shell.
