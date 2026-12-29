# AGENTS.md — ER-Modifier

Modular desktop suite for *Elden Ring* (offline / EAC-disabled via `me3`). Current phase: unified shell + **Trainer** module only (`SaveVault`, `ModManager`, `Compendium` are reserved seams).

## Always-On Rules

- **Benchmark Before Improvising:** When a feature mechanism, UX pattern, or optimization is uncertain, check mainstream best-in-class software (`WeMod`, `eldenring-practice-tool`, `Elden-Ring-Debug-Tool`, `TGA CT`, `Zed`, `PowerToys`) first to get it right in one shot without rework.
- **Environment:** Windows PowerShell 5.1 (never use `&&`/`||`; chain with `;` and check `$LASTEXITCODE`). Rust `1.100.1` Edition 2024. Game target: `eldenring.exe 2.7.2.0` (DLC).
- **Clean `me3` Dir:** Use `D:\me3-windows-amd64` (`start_online = false`, `disable_arxan = true`). Do NOT touch `C:\Users\wbx\Desktop\me3-windows` until the user explicitly asks to merge mods for compatibility testing.
- **GitHub Proxy Fallback:** On fetch timeouts, read `HKCU:\Software\Microsoft\Windows\CurrentVersion\Internet Settings` (`ProxyEnable=1` / `ProxyServer`) and pass `HTTPS_PROXY`, `HTTP_PROXY`, `CARGO_NET_GIT_FETCH_WITH_CLI=true` via process env. Never edit global git config.
- **Zero-Crash Redlines:**
  - Keep `agent/` in its own Cargo root (`[workspace]`, `panic = "abort"`, `fromsoftware-rs` `rev = "8f76807d4bb5df9e71cedf35592a12cb11c7888c"`); never mix with `app/` (`panic = "unwind"`).
  - Execute all engine calls on the main thread (`CSTaskImp` `FrameEnd`) with an `AtomicBool` lock-free idle fast path and Transition Guard (`main_player.is_some()`).
  - Auto-rollback temporary toggles/patches on disconnect; back up `.sl2` via `SaveGuard` before persistent writes.
  - **Close `eldenring.exe` before rebuilding `er_agent.dll`** (Windows locks loaded DLLs).
- **Verification Gate:** Headless core crates (`er-protocol`, `er-trainer-core`, etc.) must pass `cargo test` without the game or GPU; Release builds must have zero warnings.
- **Fast Dev Iteration:** Use `cargo build` (debug) for `app/` during active development; only run `cargo build --release` when finalizing a milestone or measuring binary size. (`agent/` builds in ~2s in release, keeping `me3` path fixed.)
- **UI Copy Rule:** Use short, mainstream gamer-friendly Chinese (FLiNG / WeMod style). Never leak internal engineering terms into UI labels.

## On-Demand Docs (Read Only When Relevant)

| Document | Read When |
| :--- | :--- |
| [docs/architecture.md](docs/architecture.md) | Adding/modifying crates, IPC protocol, seams, `SaveGuard`, `agent/` engine hooks, or `me3` integration |
| [docs/ui-guidelines.md](docs/ui-guidelines.md) | Designing or editing `app/` GPUI views, color tokens, layout, or user-facing Chinese text |
