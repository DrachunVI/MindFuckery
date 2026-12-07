# Releases — which one do I download?

Releases are on [GitHub](https://github.com/DrachunVI/MindFuckery/releases). This repository currently
ships **source code**; prebuilt packages are attached to GitHub Releases when a build is published.

## Building from source

Requirements: Windows 10/11 x64, Rust (`stable`), Visual Studio 2022 C++ Build Tools, and the Windows
10/11 SDK (`dxc.exe`).

```powershell
cargo build --release -p mindfuckery
# then copy target\release\mindfuckery.exe into your MindFuckery\bin\ folder
```

`apps/mindfuckery/payload/` (proprietary DLSS/FSR/Streamline/D3D12 SDK DLLs) is **not** in the
repository — take those DLLs from a release package or an existing runtime folder and place them under
`apps/mindfuckery/payload/` before building if you want them embedded.

## Using a release package

Release zips follow the `mindfuckery-vX.Y.Z-*.zip` naming. The **FULL** package is the complete
ready-to-run `MindFuckery\` folder (`configure.cmd`, `series-s.cmd`, `series-x.cmd`,
`bin\mindfuckery.exe`, `bin\dlss\`, `bin\fsr\`, `bin\D3D12\`, `bin\shader-replace\`); the **UPDATE** zip
only replaces `bin\mindfuckery.exe` in an existing folder. **No game files are included** — you supply
your own game folder.

## Updating without recompiling shaders

Extract a new FULL zip to a *new* folder, then copy `cache\`, `data\` and `game-dir.txt` from the old
folder. Or simply use the UPDATE zip over your existing folder. Starting from an empty `cache\`
forces a full shader recompile (slow, once per translator change).

## Verifying a download

Every release lists the SHA-256 of its zips and of `bin\mindfuckery.exe` in its notes. In PowerShell:
`Get-FileHash .\the-file.zip -Algorithm SHA256`.
