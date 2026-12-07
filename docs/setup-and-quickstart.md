# Setup, Quick Start & Save Migration Guide

> **Important:** This repository contains **only** the open-source `mindfuckery.exe` compatibility layer (`GPL-3.0-or-later`). It contains **no** game files, assets, or proprietary SDK DLLs.

---

## 1. Prerequisites & Folder Layout

To run the game, you need **two things**:
1. **Your unpacked game folder** containing `game_scarlett_master.exe`, the `.rpf` archives (`appdata0.rpf`, `common.rpf`, `levels.rpf`, etc.), and `data\ttdb\graphics\ttdb_graphics.ttpf` (`34,411,776` bytes).
2. **The MindFuckery runtime folder** with `bin\mindfuckery.exe`, `bin\dlss\`, `bin\fsr\`, `bin\D3D12\`, and `bin\shader-replace\`.

> [!WARNING]
> **Do not run `mindfuckery.exe` in an empty folder!**
> A bare `mindfuckery.exe` without the runtime folders fails immediately with:
> `Error: no replacement shaders: none of these folders exists: ...\shader-replace`

Expected `MindFuckery\` folder layout:
```text
MindFuckery\
├── bin\
│   ├── mindfuckery.exe          <-- the launcher + compatibility layer
│   ├── dlss\
│   ├── fsr\
│   ├── D3D12\
│   └── shader-replace\
├── cache\                      (created on first run — shader/pipeline cache)
├── data\                       (created on first run — settings, saves, logs)
└── game-dir.txt                 (written by the launcher when you pick the game folder)
```

---

## 2. Step-by-Step First Launch

### Step 1 — Open the launcher and pick your game folder
Run **`mindfuckery.exe`** with no arguments — the built-in graphical launcher opens.
Select your unpacked game directory (the folder containing `game_scarlett_master.exe`) in the settings; it is remembered for next time.

### Step 2 — Console profile: Series X or Series S
In the launcher choose the console profile:

| GPU VRAM | Recommended profile | Notes |
|---|---|---|
| **16–32 GB** (RTX 4080/4090/5070 Ti/5080/5090, RX 7900/9070 XT) | **Series X** | Native 4K output path, larger heaps |
| **12 GB** (RTX 3060 12GB, 4070, 5070, RX 6700 XT / 9060 XT) | **Series S** or Series X | Series S is the safer pick |
| **8–10 GB** (RTX 3070, 3070 Ti, 3080 10GB, 4060 Ti 8GB) | **Series S** | Lower memory footprint |
| **6 GB** (RTX 2060, 3060 Laptop, 4050 Laptop — *tight!*) | **Series S** | Lower texture detail in F1 if needed |

Custom profiles with their own budgets are saved in the launcher too.

### Step 3 — NVIDIA shader heap (NVIDIA GPUs, once)
By default NVIDIA's D3D12 driver limits the shader heap to **512 MiB**, which causes **`exit -2005270523` (`0x887A0005` Device Removed)** after the loading screen. Fix it once:

- In the launcher, pick a value in the **NVIDIA shader heap** row, or
- Open **Windows PowerShell as Administrator** and run:
  ```powershell
  & "C:\path\to\MindFuckery\bin\mindfuckery.exe" nv-profile --mb 4095
  ```
  *(Use `--mb 2048` or `--mb 1024` on 8 GB cards if 4095 is refused.)*

Check the current setting anytime without admin rights: `mindfuckery.exe nv-profile`.

### Step 4 — Laptop / dual-GPU users: force the dedicated GPU
If Windows routes `mindfuckery.exe` to your integrated GPU you get **`exit -1073740791` (`WaterTarget`)** on startup:
1. **Windows Settings > System > Display > Graphics** > **Add desktop app** > `MindFuckery\bin\mindfuckery.exe`.
2. Set GPU preference to **High Performance**.

### Step 5 — Press Play and wait for shader precompilation
On first launch (or after clearing `MindFuckery\cache`), **all input is intentionally held** until the pipeline counter at the top of the window reaches 100%. Once `play.log` prints `pipelines: every queued one is made, the title gets its input`, controls work.

---

## 3. Updating drivers or `mindfuckery.exe` (shader cache)

Whenever you update your **GPU driver** or `mindfuckery.exe` across a shader-translator change, **delete the `MindFuckery\cache` folder** before launching — stale cached DXIL/pipeline blobs otherwise keep being loaded. *(Deleting `cache\` never touches saves — those live in `MindFuckery\data`.)*

---

## 4. Migrating game saves from other ports

Saves are **100% compatible** across community ports of this title (Darner, VIctory, FoxHound, MindFuckery) because they all use the same Xbox save container format — **as long as you copy BOTH `saves` and `storage` into the exact folder level**:

1. **Close the game completely.**
2. Open your source save directory, e.g. `%LOCALAPPDATA%\<port>\data\7952987A\`.
3. Copy **both** the **`saves`** folder and the **`storage`** folder.
4. Paste them directly into **`MindFuckery\data\7952987A\`** so the final paths are:
   - `MindFuckery\data\7952987A\saves\`
   - `MindFuckery\data\7952987A\storage\`

> [!IMPORTANT]
> If you only copy `saves` without `storage`, or accidentally create an extra nested folder (`MindFuckery\data\7952987A\7952987A\saves`), the game treats the profile as empty and overwrites it. Keep a backup first.
