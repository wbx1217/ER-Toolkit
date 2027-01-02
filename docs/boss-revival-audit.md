# Boss 重战审计（重构前）

> 本文保留重构前的风险与依据。当前行为和限制见[重战说明](boss-rematch.md)。下文的表格、计数和代码行号对应审计时的工作区。

**首要风险是复活一场战斗时改了其他进度。** 建议将默认功能限定为重战，保留支线、奖励、赐福、结局和世界阶段。对无法安全拆开的战斗先明确限制。当前实现修改的事件标记可以随游戏保存，断开连接只撤销受管理的临时修改。

本次对当前工作区做静态审计，包含未提交的 hook 场景清理。通过脚本比对全部目录，并抽查高风险原版事件。没有运行游戏、写入存档或逐场验证。脚本引用证明依赖关系，实际触发取决于存档阶段和版本。

## 同类工具的设计边界

| 项目 | 做法 | 适合借鉴的部分 |
|---|---|---|
| [EROverlay 说明](https://github.com/soarqin/EROverlay/blob/e086acb412acd020438baa0a034183a82d9dafe2/docs/boss-revival.md) 与 [配置](https://github.com/soarqin/EROverlay/blob/e086acb412acd020438baa0a034183a82d9dafe2/src/boss/data/gen/revival.json) | 按主击败位计数。执行前确认已击败、所有位可解析、管理器稳定。先辅助位后主位，要求场景重载。按事件分支推算入口、召唤、阶段、物件初值。 | 整批预检及共用场地规则。其研究版本为 2.7.1.0，本项目目标为 2.7.2.0。作者也注明未逐场实测。 |
| [gubtool 执行逻辑](https://github.com/scolopendraa/gubtool/blob/0e0deb8e219b30268f9eff3d521f49c4559d5dfc/eldenring/src/event.rs#L276-L315) 与 [数据](https://github.com/scolopendraa/gubtool/blob/0e0deb8e219b30268f9eff3d521f49c4559d5dfc/eldenring/src/resources/bosses.rs) | 检查角色和 DLC，区分首次遭遇与后续遭遇。部分重置范围较宽，例如拉卡德涉及 3109 至 3111。 | 拆分首遇选项、数据化夜间和地图条件。直接移植有回退支线的风险。 |
| [SaveForge 数据定义和测量说明](https://github.com/oisis/EldenRing-SaveForge/blob/998d1478c45f7616cf537065d96f21a6c8995df1/backend/db/data/bosses.go#L14-L51) | 区分击败状态、额外进度、NPC 条件和世界变更，记录击杀前后与重载差异。存档编辑器有意省略部分地图瞬时状态。 | 借鉴分类和测量方法。它把部分全局击败位纳入复活，不完全符合保留世界进度的目标。 |
| [EldenRingTool 列表](https://github.com/kh0nsu/EldenRingTool/blob/68b07e6d96c7f29f4a46faa4a6bea7e693e35904/BaseBosses.tsv) | 对蕾娜菈、葛孚雷灵体和蒙葛特标注已知问题。 | 逐场标记验证范围，避免对所有条目承诺同等可靠性。 |

[逐项对照表](boss-revival-matrix.md)覆盖 208 场、448 项写入，含 43 场 DLC。目录 ID 与主标记各自唯一，每行都先清自己的主标记，46 场只清这一项。行内无重复标记，坐标与角度均为有限值。全表仅发现一个写入他人主标记的方向，另有两项辅助标记共用，均在丹恩和蕾达之间。

按主标记各匹配 207 场。169 场在 EROverlay 有本地未列的操作，160 场在本地有对方未列的操作，122 场两者兼有。gubtool 中 90 场普通重置完全相同，50 场另列首遇状态。实际匹配的 207 场中有 204 场地图、位置与角度数值一致，第 20、157、164 行不同。89 场共 102 项写入落在 SaveForge 对应的 Extra 中。各数字有重叠，不能相加。蕾达未按主位匹配，SaveForge 使用 20010761，本项目使用 7625，原版脚本中二者承担不同职责。

## 具体战斗与存档影响

下面的行号对应 [bosses.tsv](../crates/er-trainer-core/data/bosses.tsv)。优先级依据写入范围和恢复成本。

| 优先级 | 条目 | 已证实的行为与需验证的问题 |
|---|---|---|
| P0 | 182 丹恩、208 蕾达 | 丹恩清 7625，若原为真且写入成功，下次查询会把蕾达也算作存活。还共享 4566、2049449225。[塔内事件](https://github.com/Grimrukh/soulstruct-vanilla/blob/e6de1b79370755152f4f89c4a106a2d67c9ae674/eldenring/events/m20_01_00_00.evs.py#L1585-L1595)依据 7625 更新 20012149，[胜利分支](https://github.com/Grimrukh/soulstruct-vanilla/blob/e6de1b79370755152f4f89c4a106a2d67c9ae674/eldenring/events/m20_01_00_00.evs.py#L1762-L1784)也写该位。不可据此推定能完整重开团战。丹恩自身[决斗入口](https://github.com/Grimrukh/soulstruct-vanilla/blob/e6de1b79370755152f4f89c4a106a2d67c9ae674/eldenring/events/m61_49_44_00.evs.py#L141-L166)检查 2049440801 和 2049442702，两项均不在本地表。 |
| P0 | 95 龙装大树守卫 | 清 300、301。[公共事件](https://github.com/Grimrukh/soulstruct-vanilla/blob/e6de1b79370755152f4f89c4a106a2d67c9ae674/eldenring/events/common.evs.py#L1859-L1884)在黑剑相关转场设置这两个值，[王城脚本](https://github.com/Grimrukh/soulstruct-vanilla/blob/e6de1b79370755152f4f89c4a106a2d67c9ae674/eldenring/events/m11_00_00_00.evs.py#L2152-L2176)依据 300 控制场景交互。后期存档可能出现世界阶段不一致。未证明会完整恢复旧王城。 |
| P0 | 190 萝蜜娜 | 清 330 和 20010196。[封印树相关事件](https://github.com/Grimrukh/soulstruct-vanilla/blob/e6de1b79370755152f4f89c4a106a2d67c9ae674/eldenring/events/common.evs.py#L2224-L2248)检查两者，[塔内事件](https://github.com/Grimrukh/soulstruct-vanilla/blob/e6de1b79370755152f4f89c4a106a2d67c9ae674/eldenring/events/m20_01_00_00.evs.py#L1510-L1523)还检查 20010197 并涉及物品消耗。复活操作没有成套还原这些条件。已烧树档需优先隔离。 |
| P1 | 28 帕奇 | 只处理了 3683 这一项击败条件，遗漏另一条件 3691。若后者为真，[初始化](https://github.com/Grimrukh/soulstruct-vanilla/blob/e6de1b79370755152f4f89c4a106a2d67c9ae674/eldenring/events/m31_00_00_00.evs.py#L521-L533)会禁用角色并重新置为击败。表还同时设置 3682、3685，需要核对互斥的 NPC 阶段。 |
| P1 | 159 菲雅的英雄、160 死龙 | 本地改写菲雅支线 4128、4138、4139 或 4130、4131。[支线推进](https://github.com/Grimrukh/soulstruct-vanilla/blob/e6de1b79370755152f4f89c4a106a2d67c9ae674/eldenring/events/common.evs.py#L9058-L9072)同时读取 4137 和战斗结果。[梦境入口](https://github.com/Grimrukh/soulstruct-vanilla/blob/e6de1b79370755152f4f89c4a106a2d67c9ae674/eldenring/events/m12_03_00_00.evs.py#L1335-L1357)先禁用死龙，等待 12032859 再转场。本地未显式触发该入口，需区分返回菲雅处和直接重战。 |
| P1 | 4 碎星、112 红狮子城双人战 | 碎星设 9411，双人战仅清自身主位。[公共祭典](https://github.com/Grimrukh/soulstruct-vanilla/blob/e6de1b79370755152f4f89c4a106a2d67c9ae674/eldenring/events/common.evs.py#L5292-L5359)和[城内事件](https://github.com/Grimrukh/soulstruct-vanilla/blob/e6de1b79370755152f4f89c4a106a2d67c9ae674/eldenring/events/m60_51_36_00.evs.py#L510-L542)还检查 9410、9412、9413。祭典结束档与祭典中档应交叉测试，不能假定改一位可恢复场地。 |
| P1 | 3 蕾娜菈、5 拉卡德 | [学院](https://github.com/Grimrukh/soulstruct-vanilla/blob/e6de1b79370755152f4f89c4a106a2d67c9ae674/eldenring/events/m14_00_00_00.evs.py#L5067-L5095)依据 9118、3468 选择抱卵角色，[火山](https://github.com/Grimrukh/soulstruct-vanilla/blob/e6de1b79370755152f4f89c4a106a2d67c9ae674/eldenring/events/m16_00_00_00.evs.py#L2071-L2104)依据塔妮丝阶段启用蛇头。当前 [arena.rs](../hook/src/arena.rs) 只在收到复活请求后临时禁用角色。退回标题、断开后重新连接或重启游戏不会自动恢复这层清理，持久重置仍可能在。需验证死亡重试、再击败、洗点和塔妮丝交互。 |
| P2 | 奖励与特殊场次 | 47 场写入 53xxxx，9 场写入 65xxx。[物品检查](https://github.com/Grimrukh/soulstruct-vanilla/blob/e6de1b79370755152f4f89c4a106a2d67c9ae674/eldenring/events/common.evs.py#L1078-L1088)可见 65080 等与道具相关。应对照背包、拾取物和一次性奖励。仅凭编号无法认定重复掉落。另测第 173 行[分身选择](https://github.com/Grimrukh/soulstruct-vanilla/blob/e6de1b79370755152f4f89c4a106a2d67c9ae674/eldenring/events/m41_02_00_00.evs.py#L779-L790)、第 14 行[战后回忆](https://github.com/Grimrukh/soulstruct-vanilla/blob/e6de1b79370755152f4f89c4a106a2d67c9ae674/eldenring/events/m20_01_00_00.evs.py#L1535-L1555)。 |

## 执行流程与工程规范

1. **P0，防止错误对象。** [按钮](../app/src/panels/bosses.rs#L500)仅检查在世界内，存活状态也可执行永久重置。[命令入队](../app/src/ipc.rs#L645)未携带界面渲染时的角色标识，[工作线程](../app/src/ipc.rs#L805)按当前会话发出。已有 hook 校验能拦截发送后换角，无法覆盖旧界面在新会话入队的窗口。将角色标识绑定到点击、确认、备份和执行。存活时默认只传送。
2. **P0，核对备份目标。** [SaveGuard](../app/src/save_guard.rs#L67)有开关、30 秒节流和失败阻断。底层 ER-Save 的 gracevault-core/src/service/auto_backup.rs 第 146–173 行按当前选中档备份，[界面可切档](../app/src/shell/saves_ops.rs#L277)。未见与运行中存档文件的同一性检查。多档时需验证目标，节流也不保证每次重置都有独立回退点。
3. **P0，防止半重置。** [写入循环](../hook/src/ops.rs#L746)不重新检查已击败、不做整批预检。[依赖实现](https://github.com/vswarte/fromsoftware-rs/blob/8f76807d4bb5df9e71cedf35592a12cb11c7888c/crates/eldenring/src/cs/event_flag.rs#L60-L84)解析不到标记组会跳过写入，读取也返回 false。先验证组可用、目标值及会话，保留原值，辅助位先写，主位最后写，失败要能说明已改动范围。仅回读 false 不足以证明写入成功。
4. **P1，传送和并发。** [传送函数](../hook/src/patch.rs#L186)可能拆除上次在途补丁，调用无返回值的传送函数后即报成功。[落地检测](../hook/src/modifiers.rs#L299)仅依据玩家消失又出现，3600 帧超时未反馈 UI。若卸载失败仍留有补丁，[原地刷新](../hook/src/ops.rs#L766)可能在不安全的状态下进行。应在调时和写入前拒绝并发，补丁残留先清理，按目标地图、落点和入口复核后才报成功。不可在转场中盲目回写旧值。
5. **P1，夜间与显示。** [夜间判定](../crates/er-trainer-core/src/bosses.rs#L117)依赖中文名称。时间不可用时 [遥测](../hook/src/ops.rs#L264)回退为零点；[调时](../hook/src/ops.rs#L644)只提交目标时间，同帧继续重置。应使用显式条件并等待实际时间。第 196 行 DLC 死亡仪式鸟与 gubtool 有分歧，[地图脚本](https://github.com/Grimrukh/soulstruct-vanilla/blob/e6de1b79370755152f4f89c4a106a2d67c9ae674/eldenring/events/m61_47_39_00.evs.py#L28-L42)没有明显夜间门槛，暂不建议强制调时。[标记查询](../hook/src/ops.rs#L173)不可用时返回空列表，[界面](../app/src/ipc.rs#L1055)会误报全部存活。应有未知态并核对响应完整性。
6. **P1，临时恢复。** [会话计算](../hook/src/modifiers.rs#L52)在 GameMan 缺失时把 -1 纳入哈希。若此时仍有玩家且 GameDataMan 可读，[清理逻辑](../hook/src/arena.rs#L91)可能误判换角并丢弃恢复记录。身份暂缺应延后处理。重连后可依据已验证的遭遇条件重建临时显示状态，禁止自动重放永久写入。

## 建议的验证顺序

- 离线测试先覆盖全部 208 行。禁止跨 Boss 清主位，对剧情、奖励、NPC 和入口分别建立允许范围。模拟缺组、切档、双击、调时未落地、传送超时和清理失败，验证出错前后写入集合。
- 使用独立副本建立前期、灰城、烧树后、蕾达后、通关后五类进度，先测 P0，再测特殊入口和共用场地。分别从场内和异地图发起，验证战斗启动、死亡重试、重连、二次击败和重新读档。
- 在发起前、落地后、再击败后、重新读档后记录同一角色的状态差异，并用未修改的副本作对照。检查其他 Boss、支线、赐福、奖励、主线入口和备份可恢复性。普通重战只接受预期战斗差异。无法隔离的场次应标记限制并暂缓开放。
