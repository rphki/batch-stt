# BatchSTT 0.4.1

## What's new

- **The Mac version is signed and notarized by Apple.** It starts without a detour through the system settings.
- **Security updates on Linux** for components that talk to the desktop (`zbus` 5, `zvariant` 5). An older version of them, which stores the keys of AI services, still has known weaknesses: they can disturb this function, but there is no fix for it yet.

Nothing changes in how BatchSTT converts recordings. Your recordings, texts, corrections and settings stay as they are.

## Which file?

| System | File | Needs |
|---|---|---|
| Mac | `BatchSTT-mac.dmg` | Apple chip (M1 or later) and **macOS 26.2 or later** |
| Windows | `BatchSTT-windows-setup.exe` | Windows 10 or 11, 64-bit Intel or AMD processor with AVX2 |
| Debian, Ubuntu (experimental) | `BatchSTT-linux.deb` | as above, WebKitGTK 4.1 (Ubuntu 22.04 or later) |
| Fedora (experimental) | `….rpm` | as above, WebKitGTK 4.1 |

The files with the version in their name are the same installers. Intel Macs are not supported.

## Limits on Windows and Linux

- **The graphics card support has not been tried on a real graphics card yet,** only with one simulated in software. If it causes trouble, choose *Processor only*.
- M4A, MP4 and AAC are read by Windows itself, or on Linux by the `ffmpeg` you have installed. Whether AMR works depends on the system.
- The Linux version has only been tested by automatic builds so far, not by hand on a real computer.

## First start

**Mac:** open the DMG and drag BatchSTT into *Applications*. On the first start, macOS only asks whether you want to open an app from the internet.

**Windows:** the installer is not signed yet. If Windows warns, choose *More info* and *Run anyway*.

**Linux:** for example `sudo apt install ./BatchSTT-linux.deb`

**Full changelog:** https://github.com/rphki/batch-stt/compare/v0.4.0...v0.4.1
