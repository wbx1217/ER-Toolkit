# 原仅传送的 16 场重战审查

以下记录保留原审查结论。后续版本已将其中 11 场开放为[可能改变进度的特殊重战](boss-practice.md)。

以离线单人、保留当前角色进度为前提。检查进场、胜利结算、退出和重新载入。下表是公开事件脚本的静态分析，未在 2.7.2.0 实机验收。其他工具能启动战斗不能证明原档无副作用。

## 对照方式

- [EROverlay 生成器](https://github.com/soarqin/EROverlay/blob/e086acb412acd020438baa0a034183a82d9dafe2/tools/generate_boss_revival.py#L37-L99)与[生成结果](https://github.com/soarqin/EROverlay/blob/e086acb412acd020438baa0a034183a82d9dafe2/src/boss/data/gen/revival.json)提供每场的重置组合。下文简称 EO。
- [gubtool 的战斗表](https://github.com/scolopendraa/gubtool/blob/0e0deb8e219b30268f9eff3d521f49c4559d5dfc/eldenring/src/resources/bosses.rs)区分首次遭遇和再次挑战。表中包含奖励、赐福和 NPC 状态，不能整组照搬。
- [SaveForge 存档表](https://github.com/oisis/EldenRing-SaveForge/blob/998d1478c45f7616cf537065d96f21a6c8995df1/backend/db/data/bosses.go)用于交叉核对 State、Extra 和 Revive。地图归属与进场判定以各地图事件为准。
- [共享条件](../crates/er-trainer-core/src/encounters.rs)列出全部只读要求，[战斗表](../crates/er-trainer-core/data/bosses.tsv)列出实际重置项。下表的后缀与该场主击败记录同组。所有场次都必须已击杀，并通过角色、游戏内条件与目的地检查；重战不触发备份。

## 有条件开放的 5 场

游戏端在准备和提交时分别核对。条件不满足时不代为推进剧情，已发起的重战也不会自动改成传送。[奖励事件](https://github.com/Grimrukh/soulstruct-vanilla/blob/e6de1b79370755152f4f89c4a106a2d67c9ae674/eldenring/events/common.evs.py#L482-L542)涉及的领取记录只读。

| Boss | 对照与依据 | 本工具的范围和重点验收项 |
|---|---|---|
| 黑剑玛利喀斯 | EO 清首次进场，gubtool 还涉及 9116 和赐福。[灰城转换](https://github.com/Grimrukh/soulstruct-vanilla/blob/e6de1b79370755152f4f89c4a106a2d67c9ae674/eldenring/events/common.evs.py#L1846-L1892)在 9116 和 118 已完成时直接结束。[战斗](https://github.com/Grimrukh/soulstruct-vanilla/blob/e6de1b79370755152f4f89c4a106a2d67c9ae674/eldenring/events/m13_00_00_00.evs.py#L1563-L1705)另有再次入场分支。 | 已化灰且转换、赐福、首战、奖励均已记录才开放。清 2802/03/05/06 和 2821/22/23/24/26。复查不再播放转场、不重置王城赐福或复活点。 |
| 葛孚雷灵体 | EO 清 11000851，gubtool 涉及 9105 和 60520。[王城事件](https://github.com/Grimrukh/soulstruct-vanilla/blob/e6de1b79370755152f4f89c4a106a2d67c9ae674/eldenring/events/m11_00_00_00.evs.py#L3284-L3394)有雾门重试分支。 | 仅原王城，保留首次入场与护符皮袋记录。清 2852/55/56。核对雾门、通道和奖励。化灰后原场地禁止传送。 |
| 百智爵士基甸 | EO 重置讲话和雾门，gubtool 涉及 9106 和 510060。[灰城事件](https://github.com/Grimrukh/soulstruct-vanilla/blob/e6de1b79370755152f4f89c4a106a2d67c9ae674/eldenring/events/m11_05_00_00.evs.py#L785-L1000)和[讲话事件](https://github.com/Grimrukh/soulstruct-vanilla/blob/e6de1b79370755152f4f89c4a106a2d67c9ae674/eldenring/events/m11_05_00_00.evs.py#L1199-L1213)分开处理。 | 仅灰城且 11050851、11050854 均成立。清 2852/55/56，保留讲话记录。检查进雾、招式与对话。提前打断讲话的存档可能不满足条件。 |
| 熔炉骑士与混种战士 | EO 主动设置 9413。[红狮子城](https://github.com/Grimrukh/soulstruct-vanilla/blob/e6de1b79370755152f4f89c4a106a2d67c9ae674/eldenring/events/m60_51_36_00.evs.py#L940-L1026)在祭典期间禁用这组敌人。 | 仅 9413 已成立时开放，祭典前也不改。清 2802/05/06。复查城内布置、杰廉位置和双人战第二名敌人。 |
| 古龙兰斯桑克斯 | EO 同时清两处遭遇。[第一地点](https://github.com/Grimrukh/soulstruct-vanilla/blob/e6de1b79370755152f4f89c4a106a2d67c9ae674/eldenring/events/m60_37_51_00.evs.py#L133-L170)读取第二处出场记录，[第二地点](https://github.com/Grimrukh/soulstruct-vanilla/blob/e6de1b79370755152f4f89c4a106a2d67c9ae674/eldenring/events/m60_41_52_00.evs.py#L156-L207)检查首次击杀与撤退。 | 仅 1037510800 关闭、1041520820 和 530300 开启。仅清辅助位 2810，保留撤退与第一处状态。复查第二处现身、血量、祷告与第一处不重复刷出。 |

另会清各自的地图击败记录，共 5 个主记录、19 个辅助记录。游戏仍会执行原生击杀和保存逻辑。保留奖励记录不能排除额外卢恩、掉落或未列出的脚本副作用。

## 原先仅传送的 11 场及风险

| Boss | 同类实现与暂缓原因 |
|---|---|
| 碎星拉塔恩 | EO 重排 9410 至 9413 和杰廉，gubtool 涉及 9130。[祭典入口](https://github.com/Grimrukh/soulstruct-vanilla/blob/e6de1b79370755152f4f89c4a106a2d67c9ae674/eldenring/events/m60_51_36_00.evs.py#L606-L625)与[胜利](https://github.com/Grimrukh/soulstruct-vanilla/blob/e6de1b79370755152f4f89c4a106a2d67c9ae674/eldenring/events/m60_52_38_00.evs.py#L3309-L3313)共用祭典进度。无法保证城内与杰廉状态不变。 |
| 恶兆王蒙葛特 | EO 只清局部也不足以隔离[胜利结算](https://github.com/Grimrukh/soulstruct-vanilla/blob/e6de1b79370755152f4f89c4a106a2d67c9ae674/eldenring/events/m11_00_00_00.evs.py#L3111-L3149)。会补写玛尔基特的击杀、设置复活点并请求存档。 |
| 拉达冈与艾尔登之兽 | EO 和 gubtool 涉及 19000804、19001100。[胜利](https://github.com/Grimrukh/soulstruct-vanilla/blob/e6de1b79370755152f4f89c4a106a2d67c9ae674/eldenring/events/m19_00_00_00.evs.py#L404-L428)和[结局入口](https://github.com/Grimrukh/soulstruct-vanilla/blob/e6de1b79370755152f4f89c4a106a2d67c9ae674/eldenring/events/m19_00_00_00.evs.py#L76-L121)共用状态，保留可能跳过结算，清除可能重开结局。 |
| 帕奇 | EO 重写 3680 至 3697 区间，SaveForge 也涉及 3683。[洞窟事件](https://github.com/Grimrukh/soulstruct-vanilla/blob/e6de1b79370755152f4f89c4a106a2d67c9ae674/eldenring/events/m31_00_00_00.evs.py#L521-L533)会按 NPC 支线阶段直接处置角色，无法独立恢复投降战。 |
| 菲雅的英雄 | EO 清共用场地记录，gubtool 涉及 4128、4138、4139。[胜利](https://github.com/Grimrukh/soulstruct-vanilla/blob/e6de1b79370755152f4f89c4a106a2d67c9ae674/eldenring/events/common.evs.py#L9038-L9052)可使菲雅从 4127 进入 4128。 |
| 死龙弗尔桑克斯 | EO 强制入梦并清 12032870，gubtool 涉及 4130、4131。[支线](https://github.com/Grimrukh/soulstruct-vanilla/blob/e6de1b79370755152f4f89c4a106a2d67c9ae674/eldenring/events/common.evs.py#L9053-L9072)与[梦境进退](https://github.com/Grimrukh/soulstruct-vanilla/blob/e6de1b79370755152f4f89c4a106a2d67c9ae674/eldenring/events/m12_03_00_00.evs.py#L1335-L1457)共同管理死亡、退出与赐福。 |
| 龙王普拉顿桑克斯 | EO 和 gubtool 均清 71301。[躺下、传送与进场](https://github.com/Grimrukh/soulstruct-vanilla/blob/e6de1b79370755152f4f89c4a106a2d67c9ae674/eldenring/events/m13_00_00_00.evs.py#L1838-L1979)是独立流程。未证实保留赐福时死亡或重载有安全落点，也不能为重战删除原有赐福。 |
| 指头之母尤弥尔 | EO 重置入侵和计数，gubtool 涉及 400664。[教堂入侵](https://github.com/Grimrukh/soulstruct-vanilla/blob/e6de1b79370755152f4f89c4a106a2d67c9ae674/eldenring/events/m61_51_45_00.evs.py#L877-L927)依赖梅蒂尔，还受[任务阶段](https://github.com/Grimrukh/soulstruct-vanilla/blob/e6de1b79370755152f4f89c4a106a2d67c9ae674/eldenring/events/common.evs.py#L9874-L9886)控制。 |
| 落叶丹恩 | EO 触发 2049442702，gubtool 改 4909 和 2049449211。[强制传送](https://github.com/Grimrukh/soulstruct-vanilla/blob/e6de1b79370755152f4f89c4a106a2d67c9ae674/eldenring/events/m61_49_44_00.evs.py#L118-L166)与[决斗结果](https://github.com/Grimrukh/soulstruct-vanilla/blob/e6de1b79370755152f4f89c4a106a2d67c9ae674/eldenring/events/m61_49_44_00.evs.py#L350-L394)影响后续 NPC 状态，需隔离蕾达路线。 |
| 指头之母梅蒂尔 | EO 重开 2051452602，gubtool 涉及 9155、510550、72500。[教堂事件](https://github.com/Grimrukh/soulstruct-vanilla/blob/e6de1b79370755152f4f89c4a106a2d67c9ae674/eldenring/events/m61_51_45_00.evs.py#L903-L909)读取战斗结果，不能同步重置尤弥尔入口。 |
| 蕾达与同伴 | 未在对照的 EO 和 gubtool 表找到独立方案。SaveForge 使用 20010761 和多名 NPC 的记录。本工具显示的 7625 与[多人战结算](https://github.com/Grimrukh/soulstruct-vanilla/blob/e6de1b79370755152f4f89c4a106a2d67c9ae674/eldenring/events/m20_01_00_00.evs.py#L1762-L1784)、[NPC 事件](https://github.com/Grimrukh/soulstruct-vanilla/blob/e6de1b79370755152f4f89c4a106a2d67c9ae674/eldenring/events/m20_01_00_00.evs.py#L4871-L4930)不能简单互换。 |

## 验收边界

离线使用可丢弃的存档副本，分别覆盖符合条件与缺失条件的角色。每场从异地图和本地图进入，测试死亡后重试、中途退标题再载入、再次胜利和胜利后重载。对比角色槽、任务记录、赐福、复活点、奖励、相邻场地与 NPC。任一异常应停用对应重战并恢复副本。对仍受限的场次，优先在隔离副本中验证完整进退流程，避免在原档上试写任务记录。
