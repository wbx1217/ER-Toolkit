# 架构与运行安全

## 模块边界

| 模块 | 职责 |
| --- | --- |
| [app](../app/src/main.rs) | GPUI 窗口、托盘、快捷键、配置和后台任务。面板通过共享组件和动作通信，不互相依赖 |
| [er-trainer-core](../crates/er-trainer-core/src/lib.rs) | 功能注册、目录、传输和快捷键。新增修改项先查注册表 |
| [er-protocol](../crates/er-protocol/src/lib.rs) | 请求、应答、会话、参数校验。禁止 unsafe，不暴露游戏指针 |
| [er-hud-link](../crates/er-hud-link/src/lib.rs) | 版本化共享内存与事件通知，单写者发布 HUD 快照 |
| [hook](../hook/src/lib.rs) | 独立 DLL，持有游戏地址、指针、引擎调用和回滚 |
| [存档管理](save-vault-integration-spec.md) | 通过路径依赖复用相邻 ER-Save 的核心与模型 |

主程序使用 unwind。Hook 保留独立 `[workspace]`、Release `panic = "abort"` 和 [Cargo.toml](../hook/Cargo.toml) 中锁定的 fromsoftware-rs 修订。目标游戏为 2.7.2.0。Rust 2024，项目基线 1.100.1。保留根清单中 SQLite 与 Zstd 的开发调试信息设置，避免 MSVC D8050。

## 从请求到回滚

1. [桌面 IPC](../app/src/ipc.rs) 按字段跟踪[连续点击](../app/src/ipc/writes.rs)，收到[命令应答](../app/src/ipc/worker/commands.rs)再提示成功。[换角](../app/src/ipc/worker/telemetry.rs)或[断连](../app/src/ipc/worker.rs)时废弃过期请求，断连不代表回滚成功。
2. 管道只收发消息。主线程 `CSTaskImp` 的 `FrameEnd` 执行队列和连续修改，弹反专用任务在 `ChrIns_PostPhysics`。空闲先检查原子标志，避免锁和内存访问。
3. 游戏写入前检查 `main_player.is_some()`、游戏数据与会话。跳过已超时的排队请求，已执行的动作不能靠取消撤回。地址解析失败时禁用相关能力，不猜固定地址。
4. 过图后按需重施持续效果。禁止自动重放发物品、重战、永久解锁等一次性操作。断连还原临时修改，延迟回滚不得跨角色。重战保护例外见 [BOSS-01](PRODUCT-DECISIONS.md#boss-挑战)。

## 专项排查

- HUD 的发布、接收和窗口显示分别查 [hud_stream.rs](../hook/src/hud_stream.rs)、[共享协议](../crates/er-hud-link/src/lib.rs)、[HUD 窗口](../app/src/hud/mod.rs)。另见[倍率研究](target-damage-study.md)和[弹反验证](parry-verification.md)。
- me3 配置保持 `start_online = false`、`disable_arxan = true`。确认加载 `hook/target/release/er_hook.dll`。游戏和应用文件锁定时不要强杀进程。Hook 日志在 `%TEMP%\er_hook.log`。
- GitHub 拉取超时时查 `HKCU:\Software\Microsoft\Windows\CurrentVersion\Internet Settings` 的代理开关与地址。只对当前进程设置 `HTTPS_PROXY`、`HTTP_PROXY`、`CARGO_NET_GIT_FETCH_WITH_CLI=true`，不改全局 Git 配置。
