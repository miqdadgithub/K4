# How this was investigated (reproducible)

The first version of Revive (v1) was written for this Kindle, but its source
code was lost; only the two compiled programs (`home` and `revive-session`)
were left on the device. This page shows how they were studied, so that v2
could keep their behaviour. All work was **read-only**.

The v1 programs are **not** included in this repository; v2 replaces them.
In the commands below, `v1/` stands for a folder with your own copy of them.

## Tools

- [REA](https://github.com/morluto/rea) 7.0.0 (`npm install rea-agents`)
- Ghidra 12.2 (REA's decompiler provider) with a JDK 25 (Temurin)
- Standard `strings`, `file`, `sha256sum`

## REA environment

```bash
export JAVA_HOME=/path/to/jdk-25
export GHIDRA_INSTALL_DIR=/path/to/ghidra_12.2_PUBLIC
export REA_GHIDRA_CHECKPOINT_DIR=$HOME/.cache/rea-ghidra   # caches analysis between calls
npx rea doctor                                             # ghidra: available: true
```

## Commands used

```bash
# What is it? (Rust? dependency metadata? debug info left behind?)
npx rea inspect-rust-binary v1/home
npx rea audit-release-exposure v1/home

# Decompile everything to C-like pseudocode (one file per function)
npx rea decompile-all v1/revive-session --output decomp-revive-session --provider ghidra
npx rea decompile-all v1/home           --output decomp-home           --provider ghidra

# Find where a string is used, then read that function
npx rea search v1/revive-session --pattern DONT_START --provider ghidra
npx rea xrefs  v1/revive-session 0x18afa --provider ghidra   # → 0x3566c, in FUN_00035634
```

## Key functions found

| Binary | Function | Role |
|--------|----------|------|
| revive-session | `0x3572c` | `main`: directories, `--boot-check`, session lock, supervise loop |
| revive-session | `0x35634` | Return to stock: delete `DONT_START_FRAMEWORK`, run `/etc/init.d/framework start` |
| revive-session | `0x339a8` | powerd event stream (`lipc-wait-event`), `battLevel`, `settings.toml` |
| revive-session | `0x39a80`, `0x399f8` | Power-action enum: `ResetOverride`, `RenderSleepScreen`, `ArmWake`, `RunSync` |
| home | `0xdd8a8` | Start-up: framebuffer and input devices, `REVIVE_ROOT` directories |
| home | `0xdc25c` | Draws the home screen: greeting, clock, battery, Wi-Fi, menu |
| home | `0x103098` | `settings.toml` field parser |
| home | `0xf12b4` / `0xf147c` | Embedded Noto Sans Bold font and glyph mapping (fontdue) |

The pseudocode is Ghidra output, **not** the original source. It's used here to
document behaviour and to guide a rewrite.
