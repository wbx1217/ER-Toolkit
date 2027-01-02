# ER-Toolkit 协作入口

离线《艾尔登法环》工具箱。中文沟通，先说结论，区分源码确认、测试结果和实机验证。

## 按任务查阅

只查本次任务相关章节。日常问答、查路径、构建和纯格式调整无需预读文档。同一任务内，范围和文件未变就不重复读。

| 触发条件 | 查阅内容 |
| --- | --- |
| 改变行为、交互、默认值、数据处理，或判断某行为是否为缺陷 | [产品决策](docs/PRODUCT-DECISIONS.md)中对应功能，先查再改 |
| 接续未完成工作 | [交接](docs/HANDOFF.md)的待验项 |
| 改 UI | [GPUI 实现](docs/ui-guidelines.md)，布局和验收查[界面规范](docs/ui-system-spec.md) |
| 改工作区、IPC、Hook、me3 | [架构与运行安全](docs/architecture.md) |
| 改存档或 Boss 重战 | [存档边界](docs/save-vault-integration-spec.md)或[重战规则](docs/boss-rematch.md) |

## 始终遵守

- 用户最新明确决定优先。不得把有意行为当缺陷。重大风险先说明影响。新决定或反转同步更新对应条目和简短变更记录，不把建议写成决定。
- 技术问题先查源码和测试。不确定的机制或交互再对照成熟工具。只更新受影响的文档，不追加逐轮日志。
- 注释只写代码难以表达的原因、约束和安全前提。能用命名或测试说清的，不写逐行解释。保留必要的安全说明和公开接口契约。
- 先查 `git status --short`，保护已有改动。仅用隔离存档、配置和库。仅存档管理可创建备份。
- Hook 保持独立工作区。引擎操作受主线程和角色就绪检查约束。重建 DLL 前关闭游戏。只用 `D:\me3-windows-amd64`，未经明确授权不碰桌面 Mod 环境。
- 保留 Boss 复活研究，包括 `target/` 内的资料。禁止全量清理。清理前核对路径、排除链接，独有资料先复制并校验。不得用宽泛忽略规则隐藏源码。

## 开发与验证

优先使用 PowerShell 7（`pwsh`）。需兼容 Windows PowerShell 5.1 的脚本避免 `&&` 和 `||`，检查 `$LASTEXITCODE`。

- 日常复用 `target/`，运行 `cargo build --locked`。Hook 单独使用 `hook/target/`。应用 Release 限里程碑或体积测量，零警告。
- 按改动验证。主工作区用 `cargo test --locked --workspace`，Hook 用 `cargo test --locked --manifest-path hook/Cargo.toml --all-targets`。核心测试不得依赖游戏或 GPU。
- 临时构建用仓外独立 `CARGO_TARGET_DIR`，测试和截图用临时目录，结束清理。手写工具与研究数据不要放入构建目录。
