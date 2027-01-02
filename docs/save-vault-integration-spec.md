# 存档管理

玩家可见行为查[存档决策](PRODUCT-DECISIONS.md#存档管理)。本页只列集成边界和验证方法。

## 数据流

- [应用清单](../app/Cargo.toml)按路径复用 ER-Save 的 `gracevault-core` 与 `gracevault-model`。存储和状态机由上游负责，不依赖上游桌面壳。
- [vault_handle.rs](../app/src/vault_handle.rs) 管理存档库，[saves_ops.rs](../app/src/shell/saves_ops.rs) 协调后台操作，[面板](../app/src/panels/saves/mod.rs) 展示结果。分页大小由上游 `PAGE_SIZE` 决定。
- [save_import.rs](../app/src/save_import.rs) 校验导入。导入生成备份，不覆盖游戏当前存档。还原必须重新确认目标，拒绝过期预览。

## 存储边界

默认根目录为 `%LOCALAPPDATA%\ER-Toolkit\SaveVault`，可通过 `vault_dir` 更改。切换前验证可写性，拒绝与实时存档目录相同或互为上下级的路径。

| 相对目录 | 用途 |
| --- | --- |
| `snapshots/manual`、`snapshots/auto` | 手动和自动快照 |
| `snapshots/restore-points` | 还原前保护 |
| `snapshots/trainer-guard` | 只兼容旧快照的查看和还原，不新增 |
| `thumbnails`、`exports` | 截图与导出 |
| `metadata` | 数据库、备份代次与清理记录 |

快照可能共享载荷或依赖增量链。删除、回收、恢复和裁剪必须走核心服务。换库后丢弃原库的异步结果，保护外部新写入和撤销所需数据。

## 回归检查

在隔离目录运行 `cargo test --locked -p er_toolkit vault_regressions`。[用例](../app/src/vault_regressions.rs)覆盖目录重叠、损坏载荷、还原期间外部写入、旧预览、回收站集合、缩略图与新角色发现。实机待验见[交接](HANDOFF.md)。
