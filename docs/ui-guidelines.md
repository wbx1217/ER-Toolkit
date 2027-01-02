# GPUI 实现指南

## 从哪里改

以下路径相对 [app/src/shell](../app/src/shell/)。页面外观先查 [panels](../app/src/panels/)，交互和跨页状态查下表。

| 任务 | 入口 |
| --- | --- |
| 按键优先级、录制、搜索、Esc | `keybindings.rs` 的 `dispatch`。录制和配置共用 [hotkeys.rs](../app/src/hotkeys.rs) 的按键表 |
| 页面、设置、弹窗按键 | `keybindings/{pages,settings,dialogs}.rs`。已处理用 `Break(Consume)`，交给原生控件用 `Break(Propagate)`，继续分发用 `Continue(())` |
| 焦点与动作 | `trainer.rs`、`items.rs`、`bosses.rs`、`saves_ops.rs`、`settings.rs`、`dialog_focus.rs`、`hud_controls.rs` |
| 游戏修改卡片 | [页面入口](../app/src/panels/trainer.rs)统一排序、筛选和布局。[卡片目录](../app/src/panels/trainer/)中，战斗与探索查 `combat.rs`，角色查 `stats.rs`，拾取查 `pickup.rs`，照明与时间查 `world.rs`，传送与永久解锁查 `travel.rs` |
| 主题、按钮、分段与卡片 | `ui/{theme,buttons,segments,cards}.rs`。通用弹窗与提示在 `ui.rs` |

## 圆角和层级

`overflow_hidden()` 使用矩形遮罩。子元素填充早于外框绘制，悬停背景会露出四角。贴边子项须显式设置内圆角。

- 内半径为外半径减边框宽度。例如外框 8px、边框 1px，内圈 7px。
- 顶部用 `rounded_tl`、`rounded_tr`，底部用 `rounded_bl`、`rounded_br`。单行贴满时处理四角。
- 复用 [modal_card_backdrop](../app/src/shell/ui.rs) 和现有卡片组件。覆盖滚动面板的菜单用 `deferred(...).with_priority(n)` 和 `occlude()`。

## 状态与文案

- 复用 `Palette` 和共享组件。行悬停使用 `surface_hover`，选中项使用 `segment_selected`。避免按压色与选中色相同。键盘边框由 `focus_visible` 控制。
- 中文短句，优先使用玩家熟悉的词。静态按钮、菜单、占位文案不加省略号，不显示内部工程术语。
- 键帽完整显示 `Alt+1`、`Num1`、`Ctrl+F5`。修改器列表中不可点击，不参与焦点导航。
- 输入验证失败保留焦点和原值。对话框拦截底层输入。已卸载或折叠的控件不能继续持有焦点。

尺寸、选中反馈与验收见[界面规范](ui-system-spec.md)。需要了解取舍时再查[设计依据](ui-research.md)。
