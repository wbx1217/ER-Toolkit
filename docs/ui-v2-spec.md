# ER-Toolkit UI v2 Specification

## Problem Statement

ER-Toolkit already delivers core trainer capabilities, item spawning, boss respawn, and game launching, but its desktop interface suffers from several real-world friction points:

- **Invisible icons & broken symmetry:** Several Lucide icons referenced by the UI were absent from the default bundled icon pack and silently rendered blank, while sibling buttons in the same group mixed icons and plain text inconsistently.
- **Unstable scrollbar behavior:** Following the operating system's auto-hide convention caused the scrollbar to fade in and out dynamically, visually shifting card edges and creating a perception of layout instability.
- **Two competing color systems & overly stiff copywriting:** A custom palette fought with the component library's default theme tokens, weak metadata text lacked sufficient contrast, and navigation labels felt overly technical rather than natural for players.
- **Sparse layout & clunky interactions:** Full-width single-column toggle rows left large empty gaps between labels and switches; clicking required hitting the small switch thumb precisely; saving and warping to a position required two separate steps on a single slot; adding weapons lacked official weapon subtype filtering and displayed irrelevant parameters for non-weapon items; and checking effects in-game required Alt-Tabbing to a large window.

## Solution

Deliver a cohesive, calm, high-density desktop experience modeled on warm alabaster paper and restrained tarnished gold (`Notion Alabaster` aesthetic paired with concise `常用 / 工具` player copywriting):

- **Fixed always-on slim scrollbar** with unified right-gutter alignment so card borders never shift or get clipped.
- **Zero-missing bundled icon assets** plus strict **All-or-None Icon Parity** within every sibling group.
- **Unified component theme tokens** validated against WCAG AA contrast ratios (≥ 4.5:1 for primary, secondary, muted, and button text).
- **Compact 2-column whole-cell clickable switch grid** with reversible spring-animated collapsible groups, persisted collapse preferences, and automatic temporary expansion when search matches a collapsed group.
- **Frictionless 3-slot 1-click position bookmarks**, **42 official Simplified Chinese weapon subtypes** with a context-aware item toolbar, **star favorites** pinned to top for both Items and Bosses, **in-place 2-step confirmation** for permanent archive-writing unlocks, and an **active-count badge** on the global reset button.
- **External Always-On-Top Mini Mode** (`292 × 246` px) showing only 8 quick toggles, speed/damage selectors, 1-click bookmark/reset actions, and a dismissible error strip (no redundant vitals/level/runes), toggleable via header button, debounced auto-switch on entering the game world (stays in Mini Mode through brief loading screens; exits without stealing focus after prolonged Title Screen), and a global `Alt+M` show/hide hotkey.

## User Stories

1. As a player, I want the scrollbar to always remain visible as a slim subtle track in a dedicated right gutter, so that lists never jitter or clip card borders when content height changes.
2. As a player, I want there to be no setting to hide or disable the scrollbar, so that the layout contract remains predictable and uncluttered.
3. As a player, I want every icon across the sidebar, headers, cards, buttons, and modals to render crisply with no blank gaps, so that the interface looks intentional and trustworthy.
4. As a player, I want sibling buttons in the same row (e.g., all 4 time jumps, both position buttons, both permanent unlock buttons) to either all have icons or all be plain text, so that controls feel visually balanced.
5. As a player, I want warm alabaster surfaces with restrained tarnished-gold accents and crisp WCAG AA text contrast across cards, inputs, switches, and scrollbars, so that the app feels refined and easy on the eyes.
6. As a player, I want concise, familiar Chinese navigation labels (`常用`: `实时修改` / `物品生成` / `Boss 挑战`; `工具`: `存档` / `Mod` / `抗性`; `还原`; `设置`), so that I can navigate instantly without jargon.
7. As a player, I want combat toggles arranged in a compact 2-column grid where clicking anywhere on a cell toggles its switch, so that I don't waste motion aiming at a tiny thumb or scanning wide blank gaps.
8. As a player, I want the light-mode selector to use the official Simplified Chinese name `照明石` (`关闭 / 星光 / 提灯 / 照明石`), so that it matches the game's terminology.
9. As a player, I want to collapse and expand each section card with a smooth spring animation and have my preference remembered across restarts, so that I can focus on the controls I care about.
10. As a player, I want collapsed cards to display a concise active-count pill (e.g., `已开 3`), so that I can see active cheats without expanding every card.
11. As a player, I want typing in the search box (`Ctrl+K`) to temporarily expand any collapsed card that matches my query and restore my original collapsed state when I clear the search, so that search never hides matching controls.
12. As a player, I want the global `还原` button to show the count of currently active modifications (e.g., `还原 (3)`), so that I immediately know whether anything is still turned on.
13. As a player, I want the top vitals strip to be a slim single row during gameplay and collapse into a subtle waiting bar when not in-world, so that empty placeholder bars do not waste screen space.
14. As a player, I want 3 independent position bookmark slots where an empty slot offers a single `保存当前` button and a filled slot offers `覆盖` and `传送` right next to its coordinates, so that saving and warping feel effortless.
15. As a player, I want permanent unlock buttons (`永久解锁全地图`, `永久解锁全赐福`) to require an in-place second click (`确认永久解锁？` for 2.5 seconds), so that I cannot accidentally alter my save file with a stray click.
16. As a player, I want to filter weapons by all 42 official Simplified Chinese weapon subtypes (34 base + 8 DLC) grouped logically in a collapsible picker, so that I can find a specific sword, katana, or perfume bottle quickly.
17. As a player, I want the item toolbar to show only parameters relevant to the selected category (weapon subtype + upgrade + infusion for Weapons; quantity only for stackable items; clean count only for unique items like Talismans), so that irrelevant options never clutter the screen.
18. As a player, I want to star favorite items and bosses and have them pinned to the top of their lists across restarts, so that repeated spawning or boss practice requires zero searching.
19. As a player, I want to collapse and expand the Boss region filter strip smoothly, so that I can maximize visible Boss rows when needed.
20. As a player, I want a compact Always-On-Top Mini Mode containing only quick switches, speed/damage selectors, and quick bookmark/reset controls (no level, runes, blessings, or vitals bars), so that I can see live game changes without blocking the viewport.
21. As a player, I want Mini Mode to support toggling window pinning (`HWND_TOPMOST`) and a 7-step opacity menu (`100%..40%`), so that I can tailor how unobtrusively it floats over a borderless game window.
22. As a player, I want to press `Alt+M` globally to show or hide the window (whether in Full or Mini Mode) and optionally auto-switch into Mini Mode upon entering the game world, so that I rarely need to Alt-Tab.
23. As a player, I want subtle tactile press feedback and smooth Toast/Modal/Collapse transitions that respect system reduce-motion settings and stop redrawing once settled, so that the UI feels responsive without burning CPU or GPU at idle.
24. As a player, I want the sidebar footer hotkey indicator to drop redundant offline text and open Settings directly on click, so that footer status reads cleanly and acts as a shortcut.

## Implementation Decisions

- **Design System & Single Source of Truth:** Unify the custom alabaster palette (`#F6F5F2` sidebar, `#FCFCFA` canvas, `#FFFFFF` surface, `#E6E4DD` hairline, `#1F1E1C` primary text, `#57534E` secondary text, `#736E67` muted text, `#8B5E2A` tarnished-gold accent, `#15803D` emerald active switch) directly with the component library's global theme so built-in inputs, switches, and scrollbars share identical surfaces, borders, focus rings, and thumb tints.
- **Always-On Scrollbar Contract:** Force the global scrollbar mode to `Always` at application startup, omit any scrollbar preference from the Settings modal and config schema, and align scrollable panel inner right padding (`20px`) with the outer horizontal margin (`20px`) of non-scrolling header/vitals cards.
- **Zero-Missing Composite Icon Source:** Combine the component library's default asset bundle with a statically embedded extra icon bundle generated via the asset macro for all application icons outside the default list. Avoid embedding the full unused icon catalog to keep binary size lean. Enforce All-or-None Icon Parity across all peer button groups and headers.
- **Weapon Subtype Classification:** Introduce a strongly typed 42-variant weapon subtype enum in the headless trainer core crate covering all 34 base-game and 8 DLC weapon categories derived deterministically from weapon ID million-prefixes. Expose 5 grouped slices for UI presentation (`剑刃`, `钝器斧矛`, `远程与法器`, `盾牌与火把`, `幽影之地新增`), official Simplified Chinese labels, and common colloquial search aliases (e.g., `匕首`, `太刀`, `锤`, `法杖`, `弓`).
- **Context-Aware Item Toolbar & Favorites:** Conditionally display toolbar controls based on the selected item category (`Weapon` → subtype picker + upgrade + collapsible 13-type infusion drawer; stackable non-weapons → quantity only; unique single-instance items → clean count only; `All` → quantity + upgrade). Persist starred item IDs and boss IDs locally and stable-sort favorites ahead of non-favorites during filter cache rebuilds.
- **Collapsible State & Search Auto-Expand:** Wrap all 5 trainer cards, the weapon subtype picker, the infusion drawer, and the Boss region strip in the component library's spring-animated collapsible container. Persist user-collapsed section keys in local configuration. When a non-empty search query begins, snapshot the user's collapsed set and temporarily expand matching sections; restore the snapshot when the query clears.
- **Whole-Cell Switch Interaction:** Render toggle cells as a single clickable row/grid container whose click handler toggles the feature state once, keeping the nested switch visually controlled (small size, native spring thumb animation) without registering a competing change handler on the inner switch.
- **Frictionless 3-Slot Position Bookmarks:** Replace the single saved position with a fixed 3-slot array persisted locally under `bpos_0..2` (canonical block-local coordinates; legacy Havok-space `saved_pos`/`slot_0..2` entries are intentionally ignored). In Full Mode, each slot row presents `保存当前` when empty or `覆盖` + `传送` when populated. In Mini Mode, a compact bottom bar exposes quick 1-click actions (saving to empty slots or warping to filled slots plus reset).
- **In-Place 2-Step Confirmation:** Guard save-mutating permanent unlock actions (`永久解锁全地图`, `永久解锁全赐福`) with an in-place timed arm state (2.5 seconds) rendered in warning amber styling with an alert icon before executing on the second click. Night-only boss respawn while time is locked to daytime opens a confirmation modal (`需要夜晚时间`). Background ticks expire armed state automatically even without mouse movement.
- **External Always-On-Top Mini Mode & Win32 Window Control:** Implement Mini Mode inside the existing single window by resizing between full dimensions (`1040 × 680`) and mini dimensions (`292 × 246`), applying `HWND_TOPMOST` and `WS_EX_LAYERED` alpha (`100%..40%`, migrating legacy `mini_alpha` to `80%`) via lightweight pure Win32 FFI helpers. Register `Alt+M` alongside existing global hotkeys using asynchronous show/hide calls to avoid cross-thread deadlocks. When enabled in Settings, automatically enter Mini Mode on entering the game world and restore Full Mode without stealing focus (`SWP_NOACTIVATE`) on disconnect or after prolonged non-world state.
- **Mini Mode Minimalism:** Omit character vitals bars, level, blessing counts, and runes from Mini Mode because those values are already visible on the game HUD; dedicate the entire compact window to 8 core toggles, speed/damage selectors, and quick bookmark/reset actions.
- **No Agent Protocol Changes:** All UI v2 enhancements reuse existing telemetry, feature IDs, and action commands; the thin in-game agent DLL requires zero changes or rebuilds.

## Testing Decisions

- **External Behavior Focus:** Assert observable outputs—asset loading success, numeric contrast ratios, item classification/filtering/search matches, config round-trip and legacy migration—rather than internal rendering implementation details.
- **Headless Core Crate Tests:** Verify every weapon in the full catalog maps cleanly to one of the 42 official weapon subtypes, aliases like `匕首` / `太刀` / `轻大剑` / `调香瓶` match expected items, and existing item/boss/protocol/registry tests continue to pass without GPU or game processes.
- **App Crate Unit Tests:**
  - Verify every icon listed in the application's used-icon manifest loads valid non-empty SVG bytes from the composite asset source.
  - Verify exact WCAG 2.1 relative luminance contrast ratios (`≥ 4.5:1`) for the locked alabaster palette foreground/background pairs.
  - Verify configuration parsing and serialization round-trips for 3 bookmark slots, collapsed sections, favorite items/bosses, `auto_mini_in_world`, `mini_translucent`, and legacy single-position migration.
- **Static & Build Gates:** Require zero warnings from workspace `clippy --all-targets -- -D warnings`, all workspace tests green, and a clean warning-free Release build while inspecting final executable size.

## Out of Scope

- DirectX 12 `Present` / `WndProc` in-game ImGui overlay hooks inside the agent DLL (explicitly avoided to prevent crashes/conflicts with Steam Overlay, ShadowPlay, ReShade, or FrameGen mods).
- Implementing the reserved workspace modules (`存档`, `Mod`, `抗性`) beyond keeping their placeholder panels aligned with the new theme and copywriting.
- Changing any memory hook, AOB pattern, or IPC protocol inside the agent DLL.
- Customizable scrollbar visibility modes or user-editable theme palettes.

## Further Notes

- External Always-On-Top Mini Mode requires Elden Ring to run in **Borderless Windowed (无边框窗口化)** mode so Windows can composite the floating window above the game; exclusive fullscreen hides external windows.
- `Alt+M` is registered only when hotkeys are not set to `关闭` (`Off`), avoiding unwanted global hotkey grabs when users explicitly disable hotkeys.
