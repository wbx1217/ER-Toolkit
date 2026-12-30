# ER-Toolkit UI & Copywriting Guidelines (v3)

Read this document when designing or editing `app/` GPUI views, color tokens, layout, or user-facing Chinese text. Full specification: [ui-v3-spec.md](ui-v3-spec.md).

## 1. Approved Dual-Mode Visual Baseline: Precision Workbench (B) × Active Emerald Tint (C)

Sync all core tokens into `gpui_kit::component::theme::Theme` via `apply_app_theme(mode, cx)` (`Theme::change` + `Theme::update`). Default mode is **Dark**, with **Light** paired and persisted under `theme_mode` in `config.tsv`.

| Semantic Role (`ThemeColor` / Extension) | Dark (Default) | Light | Usage |
| :--- | :--- | :--- | :--- |
| `sidebar` | `#0F1115` | `#F3F4F6` | Left navigation rail & Mini Mode top/bottom bars |
| `background` | `#14171C` | `#FAFAFB` | Main canvas & Mini Mode quick-row bars |
| `group_box` | `#1B1F26` | `#FFFFFF` | Cards, lists, tables, Mini Mode chip matrix |
| `popover` | `#20252E` | `#FFFFFF` | Modals, dropdowns, tooltips |
| `accent` | `#242933` | `#EEF0F4` | Hover fill |
| `sidebar_accent` | `#232A36` | `#E4E8F0` | Active nav item & pressed states |
| `muted` | `#222731` | `#EAECEF` | Segmented tracks & hotkey chips |
| `border` | `#2A303C` | `#E2E5EC` | Crisp 1px hairlines & borderless Mini outer edge |
| `input` | `#3B4352` | `#CBD2DE` | Inputs, buttons, active segmented borders |
| `foreground` | `#E8ECF2` | `#111827` | Primary text (WCAG AA) |
| `secondary_foreground` | `#A7B0BF` | `#4B5563` | Secondary labels & inactive nav text (WCAG AA) |
| `muted_foreground` | `#7E8899` | `#64748B` | Section headers, metadata, counts (WCAG AA) |
| `primary` / `primary_foreground` | `#5B9BFF` / `#0B1220` | `#2563EB` / `#FFFFFF` | Cobalt accent, active nav icon, primary button, focus ring |
| `success` | `#22C55E` | `#16A34A` | Switches ON, Mini dots, connected status |
| `warning` | `#F59E0B` | `#B45309` | 2-step confirmation & `不可用` capability pills |
| `danger` | `#F87171` | `#DC2626` | Errors & dismissible notice banner |
| Extension `active_cell_bg` / `hover` | `rgba(34,197,94,0.10)` / `0.16` | `rgba(22,163,74,0.08)` / `0.13` | Active toggle cell tint (no inner border) |
| Extension `night_badge` / `soft` | `#818CF8` / `rgba(129,140,248,0.14)` | `#4F46E5` / `rgba(79,70,229,0.10)` | Night-only Boss moon badge |

Geometry: `radius = 5px`, `radius_lg = 8px`, `window_radius = 6px`, flat surfaces with 1px hairlines, default arrow cursor on native controls (no web `cursor_pointer`), locked `ScrollbarMode::Always`. No `hp` / `fp` / `sp` vitals tokens exist.

## 2. Layout, Icons & Interaction Rules

- **No Top Vitals Strip:** `生命 / 专注 / 精力 / Lv / 卢恩` are removed from both UI and telemetry snapshots.
- **Full-Page Independent 2-Column Flow (`实时修改`):** Cards stack tightly (`10px` gap) inside two independent columns with zero cross-column row stretching (single-column stack below `680px`):
  - **Left:** `核心战斗` (10 toggles, `A1~A0` / `Alt+1~0`, incl. `潜行模式`) → `战斗进阶` (AI / Parry / `敌情面板` + `⚙` settings & live layout tuner / Multipliers) → `自动拾取` (standalone card, header master switch, soft-dimmed body stays pre-configurable).
  - **Right:** `角色与庇佑` (manual Rune input slot + `+10万`/`+100万` relative `AddRunes` + `死亡不掉卢恩` + `大卢恩常驻` + Patch 1.12.2+ 2-line Blessing tooltips) → `照明与附魔` → `时间与移速` → `地图与传送` (3 coordinate slots + 2.5s 2-step permanent unlock guard).
- **Global Reset Hotkey:** `Alt+Backspace` (Fn: `F11`, Numpad: `Num.`). `Alt+M` toggles window visibility.
- **Night-Only Boss Badge:** Render `IconName::Moon` inside a twilight-indigo `night_badge_soft` pill beside night-only Boss names with tooltip `仅夜晚出现 · 复活时将自动切至夜晚`.
- **Borderless 3-Col Customizable Mini Mode:**
  - `WS_POPUP` frameless `HWND_TOPMOST` window (`306px` wide, dynamic height `24 + max(1, ceil(N/3))*24 + bars + 2`), 1px `border` outer hairline, rounded corners, strictly mirrors the main window's active Dark/Light theme.
  - Top `24px` drag bar: status dot + opacity menu (`40%..100%`, default `90%`) + `⚙` configurator + move handle (`IconName::Move`, Win32 drag) + pin + expand.
  - 3-col chip matrix (`24px` row height): 6px dot + ≤4-char `mini_label`; active chips use `active_cell_bg` ONLY (zero border).
  - Persisted via `mini_toggles` and `mini_bars` (`speed,damage,slots`) in `config.tsv`; editable via Mini `⚙` or `设置…` with presets (`精简 6`, `推荐 12`, `全功能 15`).
- **Zero-Missing Icons:** Serve non-default Lucide SVGs through `app/src/assets.rs` (`AppAssets`), verified by unit test.

## 3. Copywriting Rules

- **Sidebar Groups:** `常用` (`实时修改`, `物品生成`, `Boss 挑战`) · `工具` (`存档`, `Mod`, `抗性`).
- **Header Actions:** `迷你`, `全部折/展` (on `实时修改`), `还原` / `还原 (N)`.
- **No Engineering Jargon:** Never leak internal terms (`PlayerNoDead`, `RollbackAll`, `Transition Guard`, `不读当前值`, etc.) into user-facing labels.
- **Official Simplified Chinese Terms:** Use game FMG names (`照明石`, `短剑`, `刀`, `槌`, `手杖`, etc.) while keeping common aliases searchable.
