# AGENTS.md — Victory Dub

Manual for AI coding agents working on this repository.

**Victory Dub** is a fork of [eikkapine/victory-amd](https://github.com/eikkapine/victory-amd) (itself a fork of VIctory): a layer that runs Xbox Series titles on PC through D3D12, tuned for **8 GB AMD Radeon cards**.

**Reference machine (all measurements):** Intel i5-12600K · Radeon RX 6600 8 GB (RDNA2, gfx1032, ReBAR on) · 32 GB DDR4 · Windows 11.

**Goal:** a steady 30 FPS native (no frame generation) without lowering graphics. Keep looking for real fixes; do not give up at the first wall, but report honestly when a lever is measured and does not pay.

## Repository and branches

| Remote | Repository | Use |
|---|---|---|
| `dub` | `JeffeSouza/victory_dub` | This fork. Push `jeff-main` to `dub/main`. Releases live here. |
| `origin` | `eikkapine/victory-amd` | Upstream. Read-only: fetch, compare, port. |

- Work on the local branch `jeff-main`; publish with `git push dub jeff-main:main`.
- Ports from other forks (jaxe, Darner, Foxhound, Leila, RAZDA4A-XEN, …) are welcome when their license is GPL-compatible: credit the source in the commit message and in the README credits.

## Workflow

1. **Read before changing.** Find the code path, the switch that guards it and the log line that measures it.
2. **New behaviour goes behind a switch, off by default** (`VICTORY_<NAME>=1`), unless it fixes a bug with no measured cost.
3. **Build** (MSVC toolchain only, never `-gnu`). Never build while the game (`victory.exe`) is running: ask the user to close it.
4. **Test:** `cargo test --offline --locked -p xtask` plus the targeted crate tests below. Zero new warnings.
5. **Install for the user's test:** copy `target\release\victory.exe` into the user's game folder, keeping a backup of the previous exe beside it (`*.exe.bak`). Turn a switch on by appending it to the `Extra=` line of `victory.ini` (`;`-separated), after backing the ini up.
6. **The user plays; you read the logs.** The agent never launches the game. Each session writes `logs\run-*.log`, `frames-*.csv` and `settings-*.txt` in the game folder.
7. **Measure honestly:** compare A/B runs by frame time **within equal draw-count bins** (the heavy city area has 8–9k draws a frame; light areas a few thousand). Report native FPS and frame-generation FPS separately. Check for errors and device removals.
8. **Keep it or revert it.** A change that does not help or breaks the picture is reverted completely (code, exe and ini).
9. **Commit, then push** when the user asks.

## Commits, pushes and releases

- Commit atomically (`one commit = one change`) as `Jeffe <13854363+JeffeSouza@users.noreply.github.com>` (the repo's local `git config`; do not override it with `--author`). Never commit under `RAZDA4A XEN` or a personal e-mail address. End messages with the `Co-Authored-By` trailer of the agent.
- Push only when the user asks. Force-push only with explicit approval.
- Releases are made only when the user asks: `gh release create vX.Y.Z` on `JeffeSouza/victory_dub` with one zip holding `victory.exe`, `Victory-Dub-Launcher.exe` (the built `victory-launcher.exe`, renamed), `fidelityfx\`, `D3D12\`, `LICENSE` and `README.md`, all inside one top folder (`Victory-Dub-vX.Y.Z\`). Put the zip's SHA-256 in the release notes. Before building the launcher for a release, set `version` in `launcher/Cargo.toml` to the tag: the launcher's updater (`launcher/src/updater.rs`) offers any release whose tag is newer than that version, and installs only after the zip matches the SHA-256 GitHub reports (or, failing that, the one in the notes).

## Commands

```powershell
# Windows 10 D3D12 Agility SDK (once per fresh checkout; ships in the release zip)
cargo xtask agility

# Policy checks (must not gain new failures)
cargo test --offline --locked -p xtask
cargo xtask policy

# Targeted unit tests
cargo test --offline --locked -p victory-formats --lib texture::
cargo test --offline --locked -p victory-hle --lib -- xmem:: gameinput::
cargo test --offline --locked -p victory-gpu --lib -- watch:: host::panel::tests tiles::tests::show_from framegen:: wc::

# Release build of the runtime (portable x86-64-v3)
$env:RUSTFLAGS = "-C target-cpu=x86-64-v3"
cargo build --release --offline --locked -p victory

# Launcher (Rust + web UI in launcher\ui)
cd launcher; cargo build --release
```

Known policy failures that predate this fork's work (do not "fix" them by deleting files): `crates/victory-shader/src/emit/lower.rs` is over the size limit, and `launcher/ui/app.js`, `index.html`, `styles.css` are not on the file-type allowlist.

## Shader investigation toolkit

- `victory.exe translate --warm <file of 16-hex hashes> <game folder>` with `VICTORY_HOST_WAVE=64` and an empty cache folder: translates only those shaders (about 2 minutes per pass over the game files).
- `VICTORY_TRANSLATE_ONLY=<hash>` plus `VICTORY_DUMP_MATCH=<dir>;#<hash>` with `translate --list`: saves the title's container (`.cdxil`); `VICTORY_EMIT_DUMP=<dir>` saves the emitted DXIL. `victory.exe shader-info --disasm <dir>` disassembles the console code.
- Cache entries (`cache\shaders\..`) are keyed by the build fingerprint, not by the shader hash the logs use.
- Radeon GPU Analyzer (`rga -s dx12 -c gfx1032 --cs-blob <dxil> --rs-bin <root signature>`) gives VGPRs, scratch and ISA size. Translated shaders carry no root signature: compile one with `dxc -T rootsig_1_1` (`CBV_SRV_UAV_HEAP_DIRECTLY_INDEXED | SAMPLER_HEAP_DIRECTLY_INDEXED`, the root constants and the static samplers the shader binds).
- A diagnostics build's timing run logs "the card's time by command": the per-shader cost list to start from.

## Measured findings (do not redo without a new idea)

- Heavy area: the card spends ~45–50 ms a frame, spread over ~1,440 shaders of the title; the submit thread 35–60 ms. About 8,500 indirect mesh calls a frame, the pipeline changing every ~2 calls: merging them is not viable.
- `VICTORY_SCOPED_BARRIERS` stays **off** by default: on, the fog flickered in strong colours when looking at the sun, with no measured gain.
- `VICTORY_HEAP_TWIN=1` (from Darner): 2–3 ms less GPU time a frame for ~174 MB more VRAM; only for the title build it checks the hash of; needs ReBAR.
- The indirect-argument clamp (`crate::indirect`, ~2.8 ms in 177 passes a frame) is **mandatory**: the title stores mesh records as `(n, 0, 0)` or with garbage in the last two counts, which the clamp rewrites as `(n, 1, 1)` (`VICTORY_MESH_ONE_DIM`). Reading the title's records directly removed the device within seconds.
- The heaviest compute shader (`39f0e9ae…`, screen-probe ray activation, 3.2 ms) is ~75k console instructions; translated, the driver gives it 256 VGPRs, scratch and ~1 MB of ISA because the per-lane branches of `crate::structure` (decision 0003) join at blocks with hundreds of predecessors. Taking those branches wave-wide (`structure_wide`) doubled the code. A fix means a new structurisation strategy, for ~2 ms.
- `VICTORY_WIDE_REGION` (translator, **on** by default, 500 blocks): in a compute program, the per-lane branches around regions of 500+ blocks that are 80 %+ scalar instructions (`VICTORY_WIDE_REGION_SCALAR=<percent>`) are taken wave-wide, as the console takes them. Of the title's 25,790 programs it changes only `39f0e9ae` (its 9 such branches). Radeon GPU Analyzer (gfx1032): ISA 1.1 -> 0.55 MB, scratch 5.5 -> 3.5 KB a lane, still 256 VGPRs. On the RX 6600, the diagnostics build's time by command in the heavy city, two sessions: 4.56 -> 2.08 ms a frame on the card (median of 96 and 76 windows), no visual fault. Without the scalar filter (every per-lane region of 500+ blocks), 741 computes changed and none came out smaller in RGA. `=0` turns it off; `=<blocks>` sets the minimum. Both names are in the shader cache's fingerprint (re-warm after a change). Not on a host that runs console wave64 as two 32-lane waves. Not in the launcher's catalog: a catalog flag writes its env only when on, so it cannot express a default-on switch (as with `VICTORY_RECORD_PARTS`).
- The other hot computes (`f22a76fc…`, `7b2c3c1d…`, `87df9971…`) compile normally (125–256 VGPRs, little or no scratch).
- On RDNA, console wave64 compute already runs as native wave64; the two-halves split only applies to 32-lane hosts.
- Radeon GPU Profiler capture of the heavy area: barriers take 0.06 % of the frame and context rolls are low (~4.8 draws per context, none redundant). The mesh section runs at ~25–35 % wave occupancy and many computes below 25 %. Mesh shaders and most computes run in wave32: the translator sets `WaveSize` only when the program needs its lane count. Forcing wave64 with the driver experiments ("Mesh shader wave size" or "Compute shader wave size" = 64) removes the device after ~55 s; the panel's CLI alone does not. Declaring `WaveSize(64)` in the translator for every console wave64 compute program (tried as a switch, reverted) ran cleanly but gave nothing: equal or slower in every draw bin (upstream found the same on an RX 7900 XTX).
- Submit-side work has little left to win: the host's "card's clock" line shows the card 85–97 % busy in medium and heavy areas, idle behind the submitting thread only ~1–2 ms a frame. XSEmu's lean submit path (~1,800 lines from another lineage, 2.1 ms on a CPU-bound machine) was therefore not ported.
- Darner's HDR alias sharing (ee4bfd2: the R32 texture shaders write and its R9G9B9E5 view share one castable host texture, no copy between them) was ported as a switch and reverted: it worked (32+ pairs shared, none fell back, no visible fault, the RX 6600 has relaxed casting) but standing still at one spot, on against off, every draw bin matched within ~0.5 ms. Those copies cost the RX 6600 next to nothing.
- High residency priority for render targets, depth and UAVs (jaxe and Foxhound's `RESIDENCY_PRIORITY`, from 3.4 to 14.9 fps on their 8 GB card) was ported as a switch and reverted: the card sits ~1 GB over its budget (~7.4 GB of 6.7 GB), yet on against off with the same exe every draw bin matched within the noise.
- Separate sessions of the same route differ by 3–8 ms a frame in the same draw bin (two exes whose only differences were switched off did). Measure small changes inside one run with `VICTORY_AB=<seconds>,<switch>` (`crate::ab`), not session against session. `VICTORY_AB` exists only in a diagnostics build (`cargo build --release -p victory --features diagnostics`); a release build ignores it.
- Foxhound's `VICTORY_GPU_RO_SKIP` (shader writes left out of read-only GPU memory) stays off: the title asks for a read-only GPU protection on only ~11 MB, no declared write touched it, and the skip left out 0 MB a frame. Foxhound's case likely comes through the title's `VirtualProtect`, which this tree does not hook.
- `VICTORY_TITLE_PRIORITY_MAX=0`, `VICTORY_MAP_ONCE=1`, `VICTORY_ROOT_WINDOW_SPAN=1`, `VICTORY_GUARD_REST=500` and `VICTORY_PIPELINE_WAIT_MS=100` together, against three sessions without them: medium areas 5–8 ms lower median and 10–20 ms lower p95 per draw bin, the gap between frame and GPU time down from 10–15 to 3–6 ms; the heavy city (9k+ draws) about the same, as the card is the limit there. No error or visual fault. Which switch gives what is not measured.
- `VICTORY_TAKE_BLOCKS=1` and `VICTORY_TITLE_SUBMIT_MERGE=1` (from VIctory-Hydra) added on top of those five: the card's working time per frame 4–7 ms lower in every draw bin (8k: 49 -> 42 ms; 9k+: 57 -> 53 ms), frame median 1–4 ms lower from 5k draws up, frames over 100 ms 132 -> 82. The first lever measured to cut the card's own time in the heavy city. The submit patch applies on build 1.0.2.1 only (bytes compared).
- `VICTORY_STREAM_BOUND=1` with `VICTORY_WINDOW_TAILS=1` (grid `VICTORY_WINDOW_KB=512`), plus `VICTORY_TEXTURE_TURN_MAX=64` and `VICTORY_TEXTURE_BLIND_ONCE=1`, on top of the seven: card memory median 7,257 -> 6,827 MB (inside the ~6,890 MB budget for the first time), shared memory 5,810 -> 4,670 MB, frames over 100 ms 29 -> 25 a minute; frame time unchanged in every draw bin. A memory and stability gain, not a frame-rate one.
- Vesper's mesh launch (an amplification shader of ours in front of every translated mesh shader reads each indirect mesh record itself, bounded as the clamp bounds it and with `(n, 0, 0)` run as `(n, 1, 1)`, in place of the clamp pass and its two global UAV barriers per record) was ported as a switch and reverted: it ran cleanly (no refused pipeline, no visual fault, up to ~7,400 records a frame launched), but alternating every 20 s in one run the frame median matched within ~1–2 ms in every draw bin (9k+: 64.0 off, 61.6 on; 5–6k: 45.8 / 46.0) and the card's working time did not drop (43.3 off, 44.6 on). On the RX 6600 the amplification stage costs about what the clamp did. The work is kept as a patch outside the tree.
- Vesper's two translator options are kept as switches, **off** by default, for other cards: on the RX 6600 they change nothing measurable, so they cost us nothing. Measured on the 17 hottest compute shaders of the heavy area with `translate --validate --pipelines` and Radeon GPU Analyzer (gfx1032), all translating, validating and making pipelines either way. `VICTORY_NARROW_BARRIER=1` (each group barrier gets only the UAV fence its place needs, from the console's waits; any host) changed 3 of the 17 (the ocean FFT pair and one lighting pass, ~1.3 ms together), but the driver's ISA came out the same (same VGPRs and size, one `s_waitcnt` moved): the RDNA2 driver already drops the fences that are not needed. `VICTORY_RDNA_WAVE32=1` (an RDNA host runs as `WaveSize(32)` a console wave64 compute program whose cross-lane code stays inside 32-lane halves, as a 32-lane host already does; Vesper's mode that exchanges across halves was not ported) changed none: the six that declare `WaveSize(64)` (~2.3 ms) all cross halves (ballot, `ReadLaneAt`, prefix sums) or share LDS in a 64-thread group. Both names are in the shader cache's fingerprint.
- `VICTORY_FAST_PUBLISH=1` (Darner PR #314, lock-free `publish_range`) is kept **off** by default: an asking's blocks are told clean with neither the guards' lock nor their claims, set then looked at again. Alternating every 20 s in one run (6 minutes, 19 phases): frame median within -2.8..+3.6 ms per draw bin, both ways (9k+: 70.2 off, 69.5 on), frames over 100 ms 2.8 % / 3.0 %, no visual fault. The guards' lock wait did not drop (median 7.0 ms a frame off, 9.2 on): in this tree the waits come from those that take the lock alone (opening and guarding blocks), not from publishing, which already ran under the shared lock.
- `VICTORY_HYBRID_OFFLOAD=1` (after Andreww2009's hybrid E-core offload for Darner, never merged there) is kept **off** by default: background threads (pipeline makers but the screen's, DirectStorage workers, uploads ahead, sweep, bury) and the runtime's "D3D ... Background" compile threads go to the slow cores of a hybrid CPU with at least four (the i5-12600K: 4 of 16 sets, 8 runtime threads moved). A/B every 20 s, 11 + 3.5 minutes (42 phases): frame median within -2.2..+1.3 ms in every draw bin, frames over 100 ms 1.9 % / 2.0 %; the guards' lock wait doubled (median 6.6 -> 12.6 ms a frame, all threads), likely the sweep or pipeline makers holding it longer on slow cores, without reaching the frame. The first short run's -4.4 ms at 9k+ draws did not hold.
- `VICTORY_FIND_INDEX=1` (Darner PR #228, `BufferIndex`) is kept **off** by default: the shadow map's "which buffer holds this range" asks go through the sorted keys and a max-end segment tree instead of walking up to 64 buffers back, with the same 64 cap, so the answer is the walk's; the index is made again only when a buffer comes or goes. A/B every 20 s, 6.4 minutes (19 phases): frame median within -1.1..+0.3 ms from 4k draws up (9k+: 70.3 off, 69.9 on), frames over 100 ms 0.9 % / 1.5 %, no error or visual fault. Darner's -1.96 ms did not show on this machine: the walk is not where the frame goes here.
- `VICTORY_RECORD_PARTS` (Foxhound PR 504 by way of Darner PR 163) is **on** by default: the descriptor heap sync takes written ranges as whole records, each in one part, so a record whose second page alone was written is mirrored too. Two in-run A/B sessions: frame median 2–5 ms lower from 7k draws up, frames over 100 ms at 9k+ 10.7 % -> 6.6 %, lighter areas unchanged.
- The code review of 2026-12 tried the following as switches, measured them and reverted them all (the patch is kept outside the tree):
  - **Translator, rounds 1 and 2:** fast-math, early depth, uniform scalar loads, loop-invariant code motion, CFG re-merge, a waterfall for relative register moves, a loop limit per program, constant-trip loops without a counter, wide LDS access, native bitfield-extract/constant-buffer/16-bit ops, and native f16. All translated and validated. On the 17 hottest computes, Radeon GPU Analyzer (gfx1032) showed no relevant drop in VGPRs or scratch: wide LDS and the native ops gave identical DXIL; native f16 changed one shader by -2 % ISA; counter-free loops took 16 VGPRs off `7b2c3c1d` (160 -> 144) but tripled the ocean FFT's ISA. A session with round 1's batch: the card's working time per draw bin did not change. The AMD driver already does these.
  - **GPU and CPU side** (64 phases, four switches in a factorial, plus one confirming session), no measured effect: skipping the transitions to COMMON when a list closes (the buffer decays on its own); capping texture preparation at 3 ms a frame (textures still came late: median waiting queue 14k -> 16.7k, pink lamp posts); the relay thread above normal priority (seemed -3.7 ms at 9k+ in the factorial, alone 83.0 off / 83.2 on); deduplicating blend, stencil and depth-bounds settings; re-fencing the clamp. Not built, from earlier findings: a loop in the clamp-batch shader (Vesper's mesh launch removed the whole pass for nothing), alias copies (Darner's port gave nothing), a ring for the card's work list (the log shows 0 settles by "a step of ours").
  - **ReVIctory v0.2–0.5:** their 512 late-wait lists do not apply (the profile is already at 384 and the wait for "lists in the air" is 0.0 ms in every record); their watched-allocation size does not either (median compared memory here is 0.2 MB a frame, against their 42 MB).
- WSL does not help (no D3D12 path that is faster). Linux/Proton (Mesa's ACO compiler) is untested.

## Hot files

| Area | Path | Notes |
|---|---|---|
| Submit loop, swapchain, OOM guards, relay | `crates/victory-gpu/src/host.rs` | Largest shared file |
| Command lists, title barrier groups | `crates/victory-gpu/src/list.rs`, `host/rec.rs` | `scoped_barriers()` lives in `host/rec.rs` |
| Indirect execution and its clamp | `crates/victory-gpu/src/draw.rs`, `indirect.rs`, `indirect/batch.rs` | See the finding above |
| Async submit queue, stall release | `crates/victory-gpu/src/queue/behind.rs`, `queue.rs` | `VICTORY_STALL_FORCE_MS` |
| Graphics heap twin | `crates/victory-gpu/src/heap_twin.rs`, `crates/victory-hle/src/modules/xmem.rs` | `VICTORY_HEAP_TWIN` |
| Shader cache | `crates/victory-gpu/src/shader_cache.rs` | `VSH2` entries |
| Shader translator | `crates/victory-shader/src/structure.rs`, `emit/lower.rs`, `emit/mod.rs` | Any change touches every shader |
| Launcher | `launcher/src/config.rs`, `launcher/catalog/switches.json`, `launcher/ui/`, `launcher/src/updater.rs` | Writes `victory.ini`; the switch catalog (texts in PT/EN, status, measured effect) feeds the Flags screen and the base env; UI texts live in `ui/i18n.json`; the Extra box is applied last. `launcher_switches_are_read` (xtask) fails if the launcher sets a `VICTORY_*` the runtime does not read |

## Documentation

- `README.md` is in **Brazilian Portuguese**, with a one-line English summary at the top. It lists this fork's changes, the switches worth knowing and the measured performance. Update it when a switch or a default changes.
- Only name `VICTORY_*` switches in Markdown that the code reads: the `documented_switches_are_read` test fails otherwise.
- The RAZDA4A-XEN files that came along (EN/RU README rules, `WAVE.json`, `.bat` presets, the .NET launcher, its issue templates and wave reports), and victory-amd's old installer and scripts, were removed: do not bring them back.

## Never

- Commit or attach anything from the game: executables, shaders, textures, captures, saves, screenshots (`docs/asset-policy.md`).
- Write local user paths, the user's e-mail, or trademarked game or studio names in code, commits or docs (use `your_executable.exe`).
- Modify `Cargo.toml`, `Cargo.lock` or `.github/workflows/ci.yml` without asking.
- Delete branches, tags, releases or saves without asking.
