# ER-Modifier UI & Copywriting Guidelines

Read this document when designing or editing `app/` GPUI views, color tokens, layout, or user-facing Chinese text.

## 1. Approved Visual Baseline: Notion Alabaster + Tarnished Gold

| Token | Hex | Usage |
| :--- | :--- | :--- |
| Sidebar | `#F6F5F2` | Left navigation rail (warm porcelain) |
| Canvas | `#FCFCFA` | Main app background & section/table header strips |
| Surface | `#FFFFFF` | Pure white cards, lists, header, modals |
| Surface Hover | `#F5F4F0` | Instant row hover (requires stable `.id(...)`) |
| Surface Active | `#EAE7DF` | Active nav item & pressed states |
| Track | `#F0EFE9` | Segmented control recess & vital bar track |
| Border | `#E6E4DD` | Crisp 1px hairlines |
| Border Subtle | `#F0EFE9` | Inner list row dividers |
| Border Strong | `#D5D1C7` | Surface buttons, kbd chips, active segmented option |
| Text | `#1F1E1C` | Primary warm graphite text |
| Text Secondary | `#57534E` | Secondary labels & inactive nav text |
| Muted | `#736E67` | Section headers, metadata, counts (WCAG AA on `#FCFCFA`) |
| Accent (Tarnished Gold) | `#8B5E2A` | Brand emblem, active nav icon, primary button, focus ring |
| Accent Soft | `#F6EFE6` | Subtle gold tint for active badges & selected chips |
| Switch ON / Connected | `#15803D` | Emerald switches, connected & alive status dots |
| Warning / Confirm | `#A16207` text / `#FEF3C7` bg / `#FCD34D` border | In-place 2-step confirmation buttons |
| Vitals | HP `#DC2626` / FP `#4F46E5` / SP `#15803D` | Compact 38px single-row live vitals strip |
| Toast | `#1F1E1C` bg / `#FAF9F6` text | Floating animated toast |

Sync core tokens into `gpui_component::Theme` via `Theme::update(...)` so `Input`, `Switch`, and `Scrollbar` stay visually unified with custom cards.

## 2. Layout, Icons & Interaction Rules

- **Locked Always-On Scrollbar:** Force `ScrollbarMode::Always` at startup (no user toggle). Reserve a unified `20px` right gutter aligned with outer card margins.
- **Zero-Missing Icons + All-or-None Parity:** Serve non-default Lucide SVGs through `app/src/assets.rs` (`AppAssets` = `icon_assets!` + `Assets` fallback), verified by unit test. Within any sibling group (nav, card headers, time jumps, bookmark/unlock actions, numeric steppers), either every item has an icon or none do.
- **Compact Density & Whole-Cell Toggles:** Group frequent toggles into a 2-column grid with tight padding; clicking anywhere in a toggle cell flips its switch once (keep inner `Switch` controlled without a competing `.on_change`).
- **Collapsible Sections:** Use `Collapsible::new().motion_id(...)` for reversible spring expand/collapse, persist collapsed state, show active-count pills when collapsed, and temporarily auto-expand matching sections during search.
- **Mini Mode:** External Always-On-Top floating window (`~300×316`, `HWND_TOPMOST`, optional 88% alpha, `Alt+M` show/hide). Contains only quick switches, speed/damage selectors, and quick bookmark/reset actions—no vitals, level, or rune counters.
- **Permanent Write Guard:** Require an in-place 2.5s second-click confirmation (`确认永久解锁？`) for save-mutating actions.

## 3. Copywriting Rules (Concise Scheme C)

- **Sidebar Groups:** `常用` (`实时修改`, `物品生成`, `Boss 挑战`) · `工具` (`存档`, `Mod`, `抗性`).
- **Header Actions:** `迷你`, `全部折/展` (on `实时修改`), `还原` / `还原 (N)`.
- **Footer:** Launch mode switcher + `开始游戏` / `游戏运行中` + clickable hotkey badge (no redundant offline text) + `设置`.
- **Official Simplified Chinese Terms:** Use game FMG names (`照明石`, `短剑`, `刀`, `槌`, `手杖`, etc.) while keeping common aliases (`匕首`, `太刀`, `锤`, `法杖`) searchable.

| Do (User-Facing) | Don't (Internal Jargon) |
| :--- | :--- |
| 无敌模式 | `PlayerNoDead` / 不死标志位 |
| 无限生命 / 专注 / 精力 | 每帧锁 HP / MP 不耗 Flag |
| 还原 | `RollbackAll` / 逆序回滚栈 |
| 照明石 | 辉光石 / `SpEffect` 发光 |
| 已连接 · 读取中 | `Transition Guard` 保护中 |
| 复活并前往雾门 | 清除 `EventFlag` + `BonfireWarp` |
