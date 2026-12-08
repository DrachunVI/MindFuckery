# CLI Commands & Environment Variables Reference

---

## 1. CLI Subcommands (`mindfuckery.exe`)

| Command | Description |
|---|---|
| `mindfuckery.exe run "<game_exe>" --execute [--console series-x\|series-s] [--stream-budget <MB>]` | Runs the title directly (the launcher does this for you). |
| `mindfuckery.exe nv-profile` | Shows the current NVIDIA driver shader heap (`0x001ABC0F`) setting for `mindfuckery.exe` (no Admin needed). |
| `mindfuckery.exe nv-profile --mb 4095` *(or `2048`/`1024`)* | Creates/updates the `"MindFuckery (shader heap)"` NVIDIA driver profile (run from **Administrator** PowerShell/CMD). |
| `mindfuckery.exe nv-profile --remove` | Removes the `"MindFuckery (shader heap)"` NVIDIA profile (requires Administrator). |
| `mindfuckery.exe zip-logs` | Bundles `logs/*.log`, `options.ini`, `controls.ini`, `crashes.log`, and `settings.ini` into `MindFuckery\logs\mindfuckery-logs-<timestamp>.zip` with your Windows username stripped out. |
| `mindfuckery.exe config` | Displays active `MINDFUCKERY_GAME_DIR`, `MINDFUCKERY_CACHE_DIR`, and `MINDFUCKERY_DATA_DIR` paths. |

---

## 2. Environment Variables (`MINDFUCKERY_*`)

Set these as environment variables before launching (e.g. `set` in cmd or System Environment Variables), or pass them to `mindfuckery.exe run` directly:

### Input, Mouse & DualSense
| Variable | Values | Default | Description |
|---|---|---|---|
| `MINDFUCKERY_CONTROLS` | `auto`, `mnk`, `pad` | `auto` | `mnk` forces PC Mouse & Keyboard mode; `pad` disables Raw Input mouse capture; `auto` uses KB+M until a gamepad is used. |
| `MINDFUCKERY_MOUSE_SENS` | float (e.g. `1.0`, `1.5`) | `1.0` | Mouse look sensitivity multiplier (can also be set in `controls.ini`). |
| `MINDFUCKERY_MOUSE_INVERT_Y` | `0`, `1` | `0` | Inverts vertical mouse look when `1`. |
| `MINDFUCKERY_WHEEL_SCROLL_INVERT` | `0`, `1` | `0` | Inverts scroll-wheel weapon/radio cycling direction. |
| `MINDFUCKERY_VEHICLE_AUTO_CENTER` | `0`, `1` | `1` | Set `0` to keep the vehicle camera where you left it (no auto-center; build 1.0.2.1). Also `vehicle_auto_center` in `controls.ini`. |
| `MINDFUCKERY_KEYBOARD_DRIVING` | `0`, `1` | `0` | Set `1` for keyboard driving: at the wheel W / S are gas / brake, Shift / Ctrl lean, right / left mouse buttons are LB / RB (build 1.0.2.1). Also `keyboard_driving` in `controls.ini`. |
| `MINDFUCKERY_PROMPTS` | `auto`, `playstation`, `keys`, `xbox` | `auto` | In-game button icon style, chosen once at start. `auto` = key caps with `MINDFUCKERY_CONTROLS=mnk` or when no controller is connected, PlayStation symbols if a DualSense/DS4 is connected, otherwise Xbox; `keys` = PC keyboard key caps. |
| `MINDFUCKERY_DS_TRIGGERS` | `0`, `1` | `0` | Enables DualSense adaptive triggers over USB & Bluetooth. |
| `MINDFUCKERY_DS_TRIGGER_RUMBLE` | `0`, `1` | `0` | Mirrors controller rumble onto DualSense triggers. |
| `MINDFUCKERY_DS_LIGHTBAR` | `RRGGBB` hex or `off` | blue | Custom DualSense LED lightbar color (e.g. `FF0080`) or `off`. |

### Display, HDR, Upscaling & Frame Generation
| Variable | Values | Default | Description |
|---|---|---|---|
| `MINDFUCKERY_RESOLUTION` | `<WxH>` | title default | Selects the output at startup. On retail build 1.0.2.1, `3440x1440` enables native ultrawide output. `MINDFUCKERY_NATIVE_OUTPUT` and `MINDFUCKERY_NATIVE_SIZE` take precedence, in that order. |
| `MINDFUCKERY_DISPLAY_MODE` | `windowed`, `borderless`, `fullscreen` | `windowed` | Automatically enters Borderless or Exclusive Fullscreen at startup. |
| `MINDFUCKERY_DISPLAY_REFRESH` | `<Hz>` (`24..500`) | desktop | Target refresh rate when `MINDFUCKERY_DISPLAY_MODE=fullscreen`. |
| `MINDFUCKERY_DARK_TITLE` | `auto`, `1`, `0` | `auto` | Applies Windows 10/11 dark title bar (`auto` follows system theme). |
| `MINDFUCKERY_SKIP_INTRO` | `0`, `1` | `0` | Skips the intro movie at start (the 3840x2160, 450-frame first movie), straight to the menu. No later movie is skipped. |
| `MINDFUCKERY_SKIP_BINK` | `0`, `1`, `all` | `0` | Skips Bink movies: `1` those that play once (logos, intros), `all` the looping ones too (menu backgrounds, which then stay dark). Movies looked up by `GetProcAddress` are not wrapped. |
| `MINDFUCKERY_EXPOSURE` | `-2.0` .. `+2.0` | `0.0` | Live brightness offset in EV (also adjustable live in the `F1` menu). |
| `MINDFUCKERY_HDR` | `0`, `1` | `0` | Enables native HDR10 (`DXGI_COLOR_SPACE_RGB_FULL_G2084_NONE_P2020`) when Windows HDR is on. |
| `MINDFUCKERY_HDR_MAX_NITS` | `200..10000` | EDID | Overrides display peak luminance reported to the title in HDR10 mode. |
| `MINDFUCKERY_HDR_PAPER_WHITE` | `80..500` | `150` | SDR HUD / UI brightness in nits when `MINDFUCKERY_HDR=1`. |
| `MINDFUCKERY_MFG_UNLOCKER` | `0`, `1` | `0` | Loads `winmm.dll` from `mfg\` before D3D12/NGX init to unlock DLSS Frame Gen on RTX 30-series GPUs. |
| `MINDFUCKERY_MFG_UNLOCKER_DLL` | `<path>` | unset | Explicit path to MFGUnlocker `winmm.dll`. |
| `MINDFUCKERY_CVV` | `0`, `1`, `off`, `on` | `0` (`off`) | Opt-in NVIDIA NVAPI CPU-Visible VRAM (CVV) for NVIDIA GPUs with Resizable BAR / expanded BAR1 (> 256 MiB) when D3D12 `GPU_UPLOAD` is unavailable (e.g. RTX 20 Turing or Windows 10 / pre-24H2 RTX 30/40/50; also toggleable in `F1` -> `nvapi_cvv`, applies on next start). |
| `MINDFUCKERY_FG_HUDLESS` | `0`, `off`, `false`, `no` to disable | on | Frame generation excludes the title's interface (DLSS-G `HUDLess` / FSR `HUDLessColor`) by capturing the frame before the UI composite. Set to `0` only if that capture misbehaves; frame generation then works as before it existed. |
| `MINDFUCKERY_FG_PACE_MADE` | `0` to disable | on | Frame generation paces the shown frames from when the GPU has made the first generated one, not from the title's present. Before, the generated frame reached the screen a generation's GPU time late while the title's own frame kept its slot, so the gaps alternated short and long (judder at an even frame count). `0` restores the old timing. |
| `MINDFUCKERY_FG_BACKEND` | `ngx`, `streamline` | `ngx` | Backend of DLSS frame generation. `ngx` is mindfuckery's own path (Windows and Wine alike). `streamline` is opt-in: NVIDIA Streamline (`sl.interposer.dll` + `sl.dlss_g`/`sl.reflex`/`sl.pcl`/`sl.common`, `nvngx_dlssg.dll`) is loaded before the device, the direct queue and swap chain are made through its proxies, and DLSS-G generates and paces frames at each present; Reflex then goes through Streamline. Without it, nothing of Streamline is loaded. Anything missing: a warning and the plain present. |
| `MINDFUCKERY_STREAMLINE_DIR` | `<path>` | first holding `sl.interposer.dll` of `<exe>\streamline`, `<exe>\dlss`, `MINDFUCKERY_DLSS_PATH` | Streamline's folder (`MINDFUCKERY_FG_BACKEND=streamline` only). |
| `MINDFUCKERY_STREAMLINE_VERIFY` | `0` to skip | on | Authenticode signature check of `sl.interposer.dll` before it is loaded (`MINDFUCKERY_FG_BACKEND=streamline` only). |
| `MINDFUCKERY_STREAMLINE_LOG` | `<folder>` | unset | Streamline's own verbose log in that folder (`MINDFUCKERY_FG_BACKEND=streamline` only). |
| `MINDFUCKERY_SL_BUFFERS` | `2..8` | `4` | Back buffers of the swap chain while Streamline owns it (`MINDFUCKERY_FG_BACKEND=streamline` only). |
| `MINDFUCKERY_DITTOSR_PATH` | `<folder>` | `dittosr\` beside `mindfuckery.exe` | Folder holding DittoSR's `amd_fidelityfx_dx12.dll` (and its `dittosr.ini`): the upscaler `dittosr` and the frame generator `ditto` in the `F1` menu. DittoSR's frame generation is given the frame without the interface and the interface is put back over its frames unmoved (off with `MINDFUCKERY_FG_HUDLESS=0`). |
| `MINDFUCKERY_REFLEX_SLEEP` | `0` to disable | on | Reflex's pre-tick CPU sleep before each frame (`tick_begin`); `0` skips it while keeping Streamline PCL markers and Reflex initialized. |
| `MINDFUCKERY_MOUSE_CAMERA` | `direct`, `1`, `native` | unset (right stick) | Opt-in direct 1:1 mouse camera (no stick deadzone/smoothing) ported from Darner; `MINDFUCKERY_MOUSE_CAMERA_SENS` sets radians per mouse count (default `0.0015`). |
| `MINDFUCKERY_MAP_MOUSE` | `0`, `wheel` | on (mouse & keyboard) | Mouse on the world map: click = waypoint, drag = pan, wheel = zoom, right click = back. `wheel` keeps the mouse captured (no cursor): only the wheel zooms, buttons do what they do in play. |
| `MINDFUCKERY_FIRST_PERSON` | `0`, `1` | `0` | The title's own first-person view (also the `F1` `first_person` row and `F7` in game). Game build 1.0.2.1 only. |

### Mods, AMD Workarounds, Performance & Diagnostics
| Variable | Values | Default | Description |
|---|---|---|---|
| `MINDFUCKERY_NO_MODS` | `0`, `1` | `0` | Skips loading `.dll`/`.asi` files from `mods\` when `1`. |
| `MINDFUCKERY_PATCH_CONSOLE_INSNS` | `0`, `off`, `false`, `no` to disable | `1` (on) | Rewrites missing Zen 2 console instructions (`clzero` loops and standalone sites, SSE4a `insertq`/`extrq`, `monitorx`/`mwaitx`, `clwb`) to native AVX/SSE2/x86-64 code at load time on CPUs that lack them (such as Intel CPUs), avoiding Ring-0 `#UD` VEH exceptions in play. Touches nothing on CPUs that natively support those instructions (e.g. AMD Zen 2+). Set to `0` to keep all missing instructions on the VEH emulator. |
| `MINDFUCKERY_HOST_NAME` | `<file name>` (e.g. `host.exe`) | unset | From the start of `run --execute` until the mods are loaded (a `winmm.dll` proxy beside `mindfuckery.exe`, MFG Unlocker, `mods\`; a library loaded early, such as NVIDIA's, can pull the proxy in on its own), the process' main module goes by this file name, in the same folder, for mods that only start in a host program they know (`GetModuleFileNameW(NULL)` in their `DllMain`). Put back right after, so mindfuckery's own path is unchanged. `winmm.dll` is delay-loaded, so a proxy beside `mindfuckery.exe` is loaded by full path at that point instead of at process start; the log and the run summary name the `winmm.dll` in use. |
| `MINDFUCKERY_AGILITY` | `0` | unset (Agility SDK 1.620 from `bin\D3D12\`) | `0` runs on Windows' own D3D12 runtime instead of the bundled Agility SDK; buffer views then fall back to by-element. Without a `bin\D3D12\D3D12Core.dll`, or with one of another version, mindfuckery also asks Windows for that runtime or version. For bisecting `0x887A0005`. |
| `MINDFUCKERY_TRAINER` | `0`, `1` | `0` | Maps Z-ROX shared controller-hold page at `0x5A52_4F58_0000`. |
| `MINDFUCKERY_AMD_GLASS_PREPASS` | `0`, `1` | `0` | Keeps breakable-glass shader `cad3ecfdcdcf2a7d` on AMD GPUs when `1` (skipped by default on AMD to prevent `amdxc64` crash). |
| `MINDFUCKERY_LEAVE_OUT` | `<hash1>,<hash2>` | unset | Comma-separated shader hashes whose pipelines should be skipped. `0x` prefixes, any letter case and extra spaces are accepted; an invalid entry produces one warning. |
| `MINDFUCKERY_PRELOAD_THREADS` | `low`, `medium`, `high`, `max`, `<1..32>` | `high` (75%) | Worker thread count for background shader/pipeline compilation. |
| `MINDFUCKERY_PRELOAD` | `0`, `1` | `0` | Pipeline preload run: makes the pipelines earlier runs listed, saves the list and blobs, then exits before any input, so the next start's menu hold is short. `MINDFUCKERY_PRELOAD_FLUSH_S` (default `10`) is the wait for the blob writer before exiting. |
| `MINDFUCKERY_WORKER_STACK_MB` | `0`, `<1..1024>` | `64` under Wine, Rust default elsewhere | Stack size of the pipeline worker threads. Under Wine, vkd3d-proton's DXIL to SPIR-V translation can recurse past the 2 MiB default. Reserved, not committed. `0` = Rust default (2 MiB). |
| `MINDFUCKERY_GUARD_HOT` | `<ms>`, `0` | `20` under Wine, `0` elsewhere | A guarded memory block the title writes again within this time of its guarding stays unguarded that long and is re-copied at each refresh instead. Fewer write faults and protection changes, which are far more costly under Wine. `0` = off. |
| `MINDFUCKERY_WINE_NO_SPARSE` | `0`, `1` | `1` under Wine, `0` elsewhere | No reserved (tiled) buffers: ray tracing structure memory, the positions pool and streamed geometry buffers are made whole. Works around an NVIDIA driver GPU VA mapping failure under Proton + vkd3d-proton (`intermapRegisterDmaMapping: Failed to insert new mapping node`) that took the whole PC down. `0` = keep reserved buffers. |
| `MINDFUCKERY_PIPELINE_WAIT_MS` | `<ms>` (e.g. `8`) | `0` (off) | Opt-in per-frame wait budget (ms) for non-lasting graphics pipelines to eliminate shader-compilation hitches while driving. |
| `MINDFUCKERY_LISTED` | `all`, `drawn`, `none` | `all` | Which pipelines earlier runs listed are queued for at the next start. `drawn` prewarms only graphics pipelines that were actually drawn last run (plus all compute); `none` reads no list at all — the menu opens instantly and pipelines are made on demand (first-use hitches return). Also a launcher row («Прогрев пайплайнов»). |
| `MINDFUCKERY_KEEP_DRAWN_PIPELINES` | `0`, `1` | on | Keeps the graphics pipelines earlier runs drew resident instead of remaking them. `0` frees the memory at the cost of remakes. |
| `MINDFUCKERY_PIPELINE_BLOBS` | `0`, `off` | on | Driver pipeline blob cache on disk: a pipeline made once is written and reused by later runs instead of being compiled again. `0` turns it off (every pipeline is made anew). |
| `MINDFUCKERY_WARM_MANIFEST` | `0`, `off`, `false`, `no` to disable; `verify` | on | Keeps `warm-manifest-v1.bin` beside the compiled pipelines (`cache\pipelines\blobs-*\`): for each pipeline compiled in an earlier run of the same build, the name of its file there, so the next start skips a pipeline whose file is already on disk without translating its shaders first. Only used with the compiled pipelines kept on disk. Another mindfuckery build, driver, D3D12 runtime, replacement shaders, translation setting, or any other `MINDFUCKERY_`/`VKD3D_` setting except runtime-only ones (`MINDFUCKERY_LOG`, `MINDFUCKERY_PRELOAD*`, `MINDFUCKERY_KEEP_*`, `MINDFUCKERY_QUAD_PREWARM`, ...) starts a new manifest by itself. `verify` translates each such pipeline anyway, warns of any entry naming a different file, and replaces it. |
| `MINDFUCKERY_PIPELINE_BLOBS_MEMORY_MB` | `<MiB>`, `0` to disable | `1024` | Cap on the compiled pipelines kept in memory for the current run when there is no folder for them on disk; the oldest are dropped first and compiled again if asked for. `0` keeps none. Has no effect while they are kept on disk. |
| `MINDFUCKERY_CATALOG_MMAP` | `0`, `off` | on | Read the pipeline catalogs (`created-pipelines.bin`, `created-shaders.bin`) through read-only file mappings instead of private copies, so a start keeps only keys and hashes in memory. `0` copies them instead. |
| `MINDFUCKERY_DESCRIPTOR_STRIPES` | `0`, `1`, `2` | `0` (default locking) | Opt-in for testing: spreads descriptor-heap locking over more locks (up to 1,024 with `1`, 16,384 with `2`) to chase stutter in very busy scenes. Default is exactly as before. |
| `MINDFUCKERY_BORDERLESS_EXACT` | `0`, `1` | `0` | `1` makes a borderless window cover the whole monitor (no 1 px trim), which can lose the faster Composed Flip presentation and enable tearing. |
| `MINDFUCKERY_NO_TEARING` | `0`, `1` | `0` | `1` asks for composed (tearing-free) presentation; keeps the borderless window a pixel short of the monitor. |
| `MINDFUCKERY_BORDERLESS_COMPOSED` | `0`, `1` | `0` | Same composed-presentation request as `MINDFUCKERY_NO_TEARING`; also implied by an oversized swap chain. Ignored under Wine/Proton. |
| `MINDFUCKERY_LANGUAGE` | `auto`, `en`, `ru`, `de`, `fr`, `es`, `pl`, `pt-BR`, `tr`, `zh-CN`, `zh-TW` | `auto` (OS UI; Russian, Belarusian, Kazakh and Ukrainian Windows pick `ru`) | UI/overlay/CLI language (also switchable live in the `F1` menu or via `--lang`). |
| `MINDFUCKERY_DSTORAGE_WORKERS` | `<1..64>` | logical cores | Worker thread count for DirectStorage decompression. |
| `MINDFUCKERY_DSTORAGE_STAGING_MB` | `<16..512>` | `32` | DirectStorage staging buffer size in MiB for fast NVMe drives. |
| `MINDFUCKERY_STACKS_AT_KILL` | `0`, `1` | `0` | `1` prints every thread's stack when the title's 30 s watchdog kills the run (write to address 0, `+0x23cf683`), to name what the frame loop was stuck in. |
| `MINDFUCKERY_TITLE_WATCHDOG` | `0` | unset (left alone) | `0` tells the title's 30 s watchdog to quit (1.0.2.1 only), so a long stall is not ended as a crash at `+0x23cf683`. A real hang then stays a hang. |
| `MINDFUCKERY_NO_ADVISOR` | `0`, `1` | `0` | Silences startup NVIDIA shader heap and XMP/EXPO RAM speed warnings. |
| `MINDFUCKERY_D3D12_DEBUG` | `0`, `1` | `0` | Enables the Windows D3D12 debug layer (requires Graphics Tools optional feature). |
| `MINDFUCKERY_D3D12_DRED` | set / unset | unset | Device-removed data: on a device removal the log names the command each list stopped at and the faulting GPU address. Small CPU cost. |
| `MINDFUCKERY_BYTE_VIEWS` | `0` | unset (on where supported) | `0` makes every buffer view by element instead of `ID3D12Device15::TryCreateShaderResourceView` byte-offset views. For bisecting `0x887A0005`. |
| `MINDFUCKERY_SHADER_REPLACE` | `<folder>`, `0` | `bin\shader-replace` | Folder of replacement shaders; `0` runs every shader as translated (no folder needed). For bisecting `0x887A0005`. |
| `MINDFUCKERY_FAST_HEAP_TABLES` | `0`/`off` to disable (takes effect on restart) | on | Fast-path `(list.id(), heaps)` cache check in `draw::State::heap_buffers` and `view_shifts`. |
| `MINDFUCKERY_OPT_COPY_BATCH` | `0`/`off` to disable (takes effect on restart) | on | Unifies disjoint `pieces_send` + `small_send` + `heapfeed` copies into one `copy_send`, sorts/coalesces contiguous copies, and orders overlapping runs on one `ID3D12GraphicsCommandList7` with a `COPY_DEST` global enhanced barrier. |
| `MINDFUCKERY_OPT_VIEW_MIRROR` | `0`/`off` to disable (takes effect on restart) | on | Skips redundant `null_for` D3D12 calls via per-slot `null_kind`, shadows `strides` to avoid no-op WC GPU memory flushes, and uses a lock-free `is_buffer` bitset in `HostHeap::note_buffer` (on top of 64-stripe `HostHeap::made`). |
| `MINDFUCKERY_OPT_LIST_REUSE` | `0`/`off` to disable (takes effect on restart) | on | Skips redundant `HostList::clear()` in `HostList::reset()` on already-released lists, guards empty `own_back()`, and batches `SPARE_STATES`/`IDLE` locks in `list::recycle()`. |
| `MINDFUCKERY_OPT_RELEASE_HELD` | `0`/`off` to disable (takes effect on restart) | on | Skips contending on `RELEASING` during speculative `queue::release_held` calls (`try_lock` + `RECHECK` handoff), and drops completed release-only COM uploads/shadows on a bounded low-priority `mindfuckery-reaper` thread. |
| `MINDFUCKERY_RESIDENCY_PRIORITY` | `0`, `off`, `false`, `no` to disable (takes effect on restart) | on | Sets tiered WDDM residency priorities (`ID3D12Device1::SetResidencyPriority`): `HIGH` for committed render targets, depth-stencil buffers, frame-generation/sharpening surfaces, and card buffer heaps; elevated for committed UAV textures, shader-writable card buffers, and CPU-visible VRAM; untouched `NORMAL` for read-only streamed textures; `LOW` for system-memory upload/read-back/shared heaps so WDDM evicts cold textures and staging memory before hot frame targets on 6–12 GiB GPUs. `LARP_RESIDENCY_PRIORITY` is accepted as an alias. |
| `MINDFUCKERY_KEPT_MIPS_MB` | `<MiB>` | unset (as much as the card's budget leaves) | The most card memory the kept texture mip-level store may hold. Unset, kept levels drop only when the texture heaps have less free space than the budget asks for. `512` is a reasonable value on 8–12 GB cards; too low and textures are re-read when an area is revisited. |
