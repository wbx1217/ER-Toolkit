# ER-Toolkit Architecture & Engine Safety Reference

Read this document when adding or modifying crates, IPC protocol types, cross-module seams, or `hook/` engine hooks.

## 1. Repository Topology (Split-Root)

Keep the **GUI Host** and the **Injected Hook DLL** in separate Cargo roots so `panic = "abort"` and `fromsoftware-rs` (`windows 0.61`) never collide with `panic = "unwind"` and `gpui-kit` (`windows 0.62`).

```text
ER-Toolkit/
├── Cargo.toml                  # Main workspace (panic="unwind", lto="fat", opt-level="z", strip=true)
│   ├── crates/er-protocol/     # #![forbid(unsafe_code)] IPC frames, FeatureId, FeatureValue, ActionCommand, validate_item_gib
│   ├── crates/er-trainer-core/ # Headless trainer core: IPC client, FeatureRegistry, hotkeys, SaveGuard seam
│   ├── crates/er-catalog/      # (Reserved) Read-only zstd-compressed EldenData / items / graces / bosses
│   ├── crates/er-modmgr/       # (Reserved) Lossless ME3 profile (toml_edit) & mod config orchestration
│   └── app/                    # Thin GPUI shell (gpui-kit = "1.2.0", default-features = false,
│                               #   features = ["gpui-pre", "component", "assets"])
│       └── src/{catalog.rs, hud/mod.rs, shell/{mod,sidebar,mini,modals,ui}.rs, panels/{trainer,items,bosses,saves,mods,compendium}.rs}
├── hook/                       # Standalone Cargo root ([workspace], cdylib, panic="abort", lto="thin", opt-level="z", strip=true)
│   ├── src/{lib,aob,pipe,rollback,ops,modifiers,patch,parry,pickup,target,world}.rs
│   └── fromsoftware-rs pinned to rev = "8f76807d4bb5df9e71cedf35592a12cb11c7888c" (Ww2720 == 2.7.2.0)
└── docs/
    ├── architecture.md         # This file
    ├── ui-guidelines.md        # Approved visual tokens & gamer-friendly copy rules
    ├── ui-v2-spec.md           # UI v2 design spec (synced with live window/opacity/modal behavior)
    └── ui-prototypes/          # HTML prototypes reviewed before GPUI implementation
```

## 2. External Reuse

- **SaveVault:** Reuse `D:\ai-project\rust-project\ER-Save\gracevault-core` directly by `path` (single source of truth; do not copy its code).
- **Compendium:** Embed `wbx1217/EldenData`'s `src/data/enemies.json` compressed with `zstd` (lazy-decompressed only when the module is visible/opened).

## 3. State Ownership & Deep Module Rules

1. **Single owner per state:**
   - Game process RAM → `hook` (`ops.rs` dispatches IPC/telemetry/capabilities/actions; `modifiers.rs` owns continuous frame ticks, lifecycle transitions, SpEffect scaling, and symmetric rollback).
   - Shared item validation (`validate_item_gib`) → `er-protocol` (re-exported by `er-trainer-core` and called by `hook/src/world.rs`).
   - Trainer feature registry, categories (`Combat`, `Effects`, `Stats`, `World`, `Travel`), hotkeys, Mini Mode quick toggles, search keywords, and persistence policy → `er-trainer-core::FeatureRegistry`.
   - Static item & boss catalogs → `app/src/catalog.rs` (`SharedCatalogs` using `OnceLock`, parsed lazily at most once and shared by UI + IPC worker).
   - `.sl2` saves & SQLite backup vault → `gracevault-core` (accessed by trainer only via `SaveGuard` seam).
   - `eldenring.me3` & mod `.toml`/`.ini` files → `er-modmgr`.
   - UI theme, module visibility, sidebar/header, modals, shared table/toggle widgets → `app/shell`.
2. **Protocol & unsafe isolation:** `er-protocol` enforces `#![forbid(unsafe_code)]`. All game offsets, raw pointers, VMTs, and `unsafe` live exclusively in `hook/`.
3. **Panel isolation:** `app/src/panels/*` MUST NEVER `use` each other. Shared UI primitives (`whole_cell_toggle`, `collapsible_card`, `fav_star_btn`, `table_card_shell`) live in `app/src/shell/ui.rs`.
4. **Data-driven controls:** Define every trainer capability once in `FeatureRegistry` (5 categories, hotkey slot, Mini Mode slot/label, search keywords, persistence flag). Combat toggles, global hotkeys, Mini Mode quick toggles, and card search all derive from this single registry.
5. **True zero-cost module hiding:** Hiding a `ModuleId` removes its sidebar tab, skips catalog parsing (`SharedCatalogs` stays uninitialized), skips search cache rebuilds, skips `FetchLocalizedNames` when `ItemSpawner` is hidden, and pauses Boss flag polling when `BossRespawn` is inactive or in Mini Mode.
6. **Persistent vs temporary policy:** Never auto-reapply destructive/persistent actions (permanent Grace, Boss respawn, `ItemGib`, persistent stats) on app startup.

## 4. Runtime Stability & Engine Safety Details

- **Main-thread dispatch only:** Every gameplay/engine call executes inside `CSTaskImp::run_recurring`:
  - `CSTaskGroupIndex::FrameEnd`: IPC request queue + `modifiers::apply_continuous_modifiers`.
  - `CSTaskGroupIndex::ChrIns_PostPhysics`: `parry::tick_post_physics()` (Parry Assist hitbox wireframes + Full-Frame Parry active-window extension), lock-free idle when both flags are off.
- **Timeout cancellation:** Normal client requests carry a cancel flag so timed-out requests never execute later after a game stutter; disconnect `RollbackAll` is non-cancellable so rollback always completes.
- **Zero-overhead idle fast path:** `ConnectNamedPipe` blocks in the kernel (`PIPE_WAIT | PIPE_REJECT_REMOTE_CLIENTS`, 0% CPU when UI is closed). `FrameEnd` checks an `AtomicBool` (`Acquire`) before touching any mutex or game memory.
- **Transition Guard & Character Session Lifecycle:**
  - Verify `WorldChrMan::instance()` → `main_player.is_some()` and `GameDataMan::instance()` before any gameplay write.
  - `TelemetrySnapshot.session_id` hashes `(GameMan.save_slot, PlayerGameData.character_name)` via FNV-1a (`0` when not in world). Character switches preserve active toggles while resetting character-scoped transient state (re-capturing Great Rune baseline, re-anchoring `FREEZE_TIME`, clearing pending warps/deferred flags, and clearing UI Boss cache); returning from loading/title screen re-enforces singleton/param-backed toggles and re-anchors `FREEZE_TIME` when coming back from Title Screen.
  - Deferred rollback flags (`dbg_flags_reset_pending`, `time_reset_pending`, `pickup_ranges_restore_pending`, `sentry_remove_pending`, `light_remove_pending`, `mount_speed_reset_pending`, `god_mode_reset_pending`, `speed_reset_pending`) guarantee cleanup even if singletons or `main_player` are temporarily unavailable during disconnect/loading.
- **Declarative Continuous Invariant Rule:** Fields reset by engine transitions (`WorldAreaTime`, loading screens, death, bonfire rest, dismount) are enforced inside `modifiers::apply_continuous_modifiers()`. `SpecialEffectEntry` mutations traverse the linked list via raw `*mut` pointers from `&mut self` (never casting `&T -> *mut T`), storing original buff durations in `HashMap<usize, f32>` to prevent compounding.
- **Strict AOB & Capability Contract:** All 17 engine addresses (including `MapItemMan`) resolve purely via AOB signatures with zero blind hardcoded RVA fallbacks. `GetCapabilities` validates live AOBs and opcodes; missing/conflicting signatures return `available: false` with a user-facing reason, and the UI disables only those controls with an `不可用` badge.
- **Auto Pickup Hook:** `hook/src/pickup.rs` hooks `CSActionButtonManImp::ExecActionButton` and scales only enabled `MATERIAL_IDS` (minus optional `MINE_STONE_IDS`) and `ENEMY_DROP_IDS` in `ActionButtonParam`, leaving chests, graces, world items, and lost runes at vanilla 1x range.
- **Target HUD Sampler (`hook/src/target.rs`):** Pure read-only snapshot via `fromsoftware-rs` (`WorldChrMan::main_player.locked_on_enemy`, `ChrInsModuleContainer`, `CSChrSuperArmorModule`, `SoloParamRepository::<NpcParam>`, active `SpecialEffect` `damage_cut_rate` folding) plus `ChrResistModule` read at offset `0x20` guarded by compile-time `offset_of!` assertions on neighboring fields. Zero new AOBs, zero DX12 hooks, zero game memory writes. Polled only while `hud_active && in_world` (default 20Hz while locked, backed off to 180ms while unlocked). `ids::TARGET_HUD` is an app-side overlay toggle registered in `FeatureRegistry` for search and Mini Mode metadata.
- **Target HUD Overlay (`app/src/hud/mod.rs`):** Secondary frameless GPUI `WindowKind::PopUp` + `WindowBackgroundAppearance::Transparent` window using Win32 `WS_EX_TOOLWINDOW | WS_EX_TOPMOST | WS_EX_NOACTIVATE | WS_EX_LAYERED | WS_EX_TRANSPARENT` with `SetLayeredWindowAttributes(hwnd, 0, 255, LWA_ALPHA)` (keeps layered click-through visible while DirectComposition preserves per-pixel alpha) when locked, cleared in drag-positioning mode. Binds visibility & client rect to foreground `eldenring.exe`; embeds 29 compressed Elden Ring PNGs (`278.1 KB`) under `app/assets/hud/`.
- **Save safety:** `RollingFileSaveAdapter` lazily re-discovers the most recently modified `%APPDATA%\EldenRing\<steam_id>\ER0000.sl2`, serializes backups under lock, writes atomically via `.tmp` + rename, and prunes only `ER0000_*.sl2`.
- **IPC Concurrency Hygiene:** `app/src/ipc.rs` uses per-field sequence-tracked `PendingOverrides` (no global 400ms mask), atomic lock-held RMW helpers (`toggle_bool`, `toggle_pickup_mask_bit`, `adjust_int`), post-Ack success toasts, and batched CJK-filtered `FetchLocalizedNames`.
- **Diagnostic logging:** Lightweight timestamped hook logs live at `%TEMP%\er_hook.log`.

## 5. Interface Contract Summary

- `er-protocol`: `FeatureId(u16)`, `FeatureValue::{Bool, Int, Float}`, `BlockWarpTarget`, `validate_item_gib`, `pickup_mask`, `ids::{GOD_MODE..SPIRIT_ASH_BLESSING, PARRY_ASSIST, FULL_FRAME_PARRY, TARGET_HUD, AUTO_PICKUP*}`, `ActionCommand::{SetTime, AdvanceTimeHours, WarpCoords, WarpBlock, ItemGib, UnlockMap, UnlockGrace, ApplySpEffect, RemoveSpEffect, ResetEventFlags, RollbackAll}`, `TelemetrySnapshot` (incl. `session_id`), `TargetSnapshot`, `FeatureCapability`, `HookRequest` (incl. `GetTargetSnapshot`), `HookResponse` (incl. `Target`).
- `er-trainer-core`: `SaveGuard` (`RollingFileSaveAdapter` / `NoopSaveAdapter` / future `GraceVaultSaveAdapter`), `TrainerTransport` (`NamedPipeTransport`), `FeatureRegistry` (5 categories, hotkeys, Mini Mode), `TrainerService<T, S>` (incl. `capabilities()`).
- `er-modmgr` (reserved): `ModKind`, `ApplyMode::{HotReloadOnSave, RestartGameRequired}`, `ModProfileStore`.
- `er-catalog` (reserved): `CatalogDomain::{Enemies, Items, Graces, Bosses, SpEffects}`, `CatalogIndex`.
- `app`: `SharedCatalogs`, `ModuleId`, `Palette`, shared widgets (`shell/ui.rs`), `shell/sidebar.rs`, `shell/modals.rs`, `shell/mini.rs`.

## 6. Stage Progress

- **Stage 0 (Verified live in `eldenring.exe 2.7.2.0`):** `me3`-loaded `er_hook.dll`, Named Pipe + `FrameEnd` + `PlayerNoDead` + disconnect rollback + auto-reconnect.
- **Phase 1+ (Compiled, unit-tested & hardened):** Split-root workspace, strict AOB (17/17 verified on 2.7.2.0) + live `GetCapabilities`, `FeatureRegistry` single source of truth, lazy `SharedCatalogs`, auto-pickup & parry assist/full-frame parry, session-aware rollback & per-field optimistic IPC, and **方案 B · 赐福工坊** GPUI shell.
