# AGENTS.md — RAZDA4A XEN (`dev` source branch)

Autonomous engineering manual for AI coding agents working in parallel chats on this repo.
**Target hardware baseline:** Ryzen 5 5600 (6C/12T) · Radeon RX 9060 XT 16 GB · **16 GB RAM** · **Windows 10 (19045)**.

## Autonomous End-to-End Protocol

1. **Self-isolate in a fresh Git worktree (FIRST step, before any edit):**
   ```powershell
   git fetch xen dev
   git worktree add ../wt-<short-slug> -b feat/<short-slug> xen/dev
   cd ../wt-<short-slug>
   ```
   Check `git worktree list` first to avoid colliding with another active chat's folder, branch, or hot file (`host.rs`).
2. **Build & test using shared `CARGO_TARGET_DIR`:**
   Use the shared `CARGO_TARGET_DIR` so parallel Rust builds queue safely instead of exhausting 16 GB RAM. Never run `cargo`/`rustc`/`dotnet build` while `RAZDA4A_XEN.exe` or `victory.exe` is running.
3. **Wait politely for `heavy.lock` before running GPU tests/benchmarks:**
   Only ONE chat may run the runtime binary or `warm` at a time. Check the workspace's `heavy.lock`, or the environment variable that overrides that path (the `VICTORY` prefix plus `HEAVY_LOCK`), and active GPU runtime processes. Never kill another chat's benchmark.
4. **Verify via controlled A/B benchmark (Native FPS separate from FG):**
   Always measure pure **Native FPS (FG OFF)** separately from **Displayed FPS (FG 2x)** on identical warm-cache runs; confirm `0` errors, `0` OOMs, and record exact verdicts in `docs/reports/checkpoint-NN.md`. If an experiment regresses, reject or revert cleanly.
5. **Follow README & Documentation Rules (`docs/README-RULES.md`):**
   - **Strictly 2 languages only:** English (`README.md`, `docs/en/`) and Russian (`README.ru.md`, `docs/ru/`). Never re-add `zh`/`es`/`pt-BR`.
   - **Separate `main` vs `dev` READMEs:** `main` is the compact end-user release page (~65–85 lines, About + `main`/`dev` split near the top, deep tables/FAQ/changelog in `docs/{en,ru}/`); `dev` is the developer & self-builder manual. **Never copy `dev` README onto `main` or vice-versa.**
   - **Mandatory `main` README sync on every push to `main`:** every `main` release push MUST update `README.md`, `README.ru.md`, `WAVE.json`, `SHA256SUMS.txt`, and affected `docs/{en,ru}/*.md` together. Never hardcode SHA-256 hashes inside README prose — link to `SHA256SUMS.txt`.
6. **Land cleanly (parallel-safe, NO force-push!) & clean up:**
   - Run `cargo test --offline --locked -p xtask` and `cargo xtask policy` (must pass `100%`).
   - Commit atomically (`one commit = one change`) as `Jeffe <13854363+JeffeSouza@users.noreply.github.com>` (the repo's local `git config`; do not override it with `--author`). Never commit under `RAZDA4A XEN` or a personal e-mail address.
   - `git fetch xen dev && git rebase xen/dev` -> push feature branch (`git push -u xen feat/<short-slug>`). Never `git push --force` to `dev` or `main`.
   - **Never push to `main` without explicit owner approval.** When promoting an approved release to `main`, update `RAZDA4A_XEN.exe`, `RAZDA4A XEN Launcher.exe`, `presets\*.bat` (UTF-8 without BOM), `WAVE.json`, `SHA256SUMS.txt`, and the user-facing `main` EN/RU `README*.md` + `docs/{en,ru}/*.md`.

## Commands

```powershell
# 1. Windows 10 D3D12 Agility SDK (once per fresh checkout)
cargo xtask agility

# 2. Policy & switch-documentation checks (MUST pass before every commit)
cargo test --offline --locked -p xtask
cargo xtask policy

# 3. Targeted fast unit tests (MSVC toolchain ONLY, NEVER -gnu)
cargo test --offline --locked -p victory-formats --lib texture::
cargo test --offline --locked -p victory-hle --lib -- xmem:: gameinput::
cargo test --offline --locked -p victory-gpu --lib -- watch:: host::panel::tests tiles::tests::show_from framegen:: wc::

# 4. Portable x86-64-v3 release build
$env:RUSTFLAGS = "-C target-cpu=x86-64-v3"
cargo build --release --offline --locked -p victory

# 5. Build .NET 8 WPF GUI launcher
dotnet publish tools\launcher\Razda4aXen.Launcher.csproj -c Release -r win-x64 --self-contained false -p:PublishSingleFile=true

# 6. Pre-warm newly recorded shaders (requires heavy.lock)
target\release\victory.exe warm --used --jobs 6
```

## Boundaries

### Always
- Follow [`docs/README-RULES.md`](docs/README-RULES.md) on every `dev` and `main` documentation change.
- Run `cargo test --offline --locked -p xtask` + targeted crate tests before every commit; keep zero new warnings.
- Report Native FPS and Frame Generation FPS strictly separately.
- Preserve `LICENSE` (`GPL-3.0-or-later`) and full source availability on `dev`.

### Ask First
- Pushing to `main` (always requires explicit owner approval).
- Modifying `Cargo.toml` or `Cargo.lock` (breaks `--offline --locked` builds).
- Deleting repositories, force-pushing shared branches, or changing `.github/workflows/ci.yml`.
- Resolving non-trivial merge conflicts if another parallel chat modified the same lines in `host.rs`.

### Never
- Commit proprietary game dumps, executables, shaders, textures, captures, screenshots, or local user paths (`docs/asset-policy.md`, Rule #1).
- Use trademarked game/studio names, `game_scarlett`, or unrelated third-party fork names in code comments, READMEs, launchers, or docs (always use `your_executable.exe` / `ваш_запускной_файл.exe`).
- Write nonexistent env var names with the `VICTORY_` prefix inside any `.md` on `dev` (breaks `documented_switches_are_read`).
- Develop source code directly on `main`, build with `-gnu`, enable `VICTORY_SCALAR_SPLITS=1`, or put `VICTORY_FILE_PHYSICAL` temp files on slow DRAM-less SATA SSDs.
- Break solved invariants: character faces (`VICTORY_COMPUTE_WAIT_MS=5000`), RDNA4 crash shield (`240cb516c1af0bc3`), FSR 4.1.2 ML (`VICTORY_FSR_PC=1`), HUD-less FSR 3.1.6 FG (`VICTORY_FRAMEGEN_HUDLESS=1`), tearing swapchain (`VICTORY_ALLOW_TEARING=1`, `VICTORY_VSYNC=0`), and 16 GB RAM OOM guards (`PRELUDES`, `recycle_landed`, `VICTORY_SEGMENT_TIGHT=92`).

## Architecture & Hot Files

| Area | Path | Notes |
|---|---|---|
| Submit loop, swapchain, OOM & preludes | `crates/victory-gpu/src/host.rs` | Shared hot file — check active worktrees first |
| FSR 3.1.6 FG & `HUDLessColor` ring | `crates/victory-gpu/src/framegen.rs` | 3-slot RGBA8 HUD-less capture + fallback |
| Command lists & recycling | `crates/victory-gpu/src/list.rs` | `recycle_landed`, stack `Few<Barrier, 16>`, `write_epoch` |
| Copy-back & AVX2 diffing | `crates/victory-gpu/src/shadow.rs`, `land.rs` | 128 B AVX2 `vptest`, fused `Shadow::take`, work-stealing `Pool` |
| Descriptors & placed textures | `crates/victory-gpu/src/descriptor.rs`, `descriptor/host.rs`, `resource.rs` | `canonical_placed`, `DirectSrvCache`, `SrvReadableCache`, 64-sharded `PLACED_TEXTURES` |
| Async submit queue & CBV | `crates/victory-gpu/src/queue/behind.rs`, `port_cbv.rs` | Unlocked `unfold`, lock-free `wake()`, TLS stats |
| Physical memory & NVMe backing | `crates/victory-hle/src/modules/xmem.rs` | `VICTORY_FILE_PHYSICAL=1` (`FILE_FLAG_DELETE_ON_CLOSE`) |
| PC KBM controls & Skip Intro | `crates/victory-hle/src/modules/gameinput.rs`, `bink.rs` | `VICTORY_KBM_PC=1`, `VICTORY_SKIP_INTRO=1` |
| `.NET 8 WPF` GUI Launcher | `tools/launcher/` | Zero-NuGet dark graphite launcher (`RAZDA4A XEN Launcher.exe`) |
