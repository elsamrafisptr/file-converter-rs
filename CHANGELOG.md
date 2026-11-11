# Changelog

All notable changes to File Converter. Also on the website: https://elsamrafisptr.github.io/file-converter-rs/changelog.html

## 0.1.3 — 2026-11-11

### Added
- `--json` for `list` and `convert`: machine-readable output for scripts and agents.
- `convert --output-dir DIR` (`-o`): write the converted files into another folder.
- `convert --to TYPE` (mp4, mp3, jpg, …): convert with default settings, without a preset.
- `file-converter check`: lists missing converters and the command that installs them (also with `--json`).
- `convert --jobs N` (`-j`): how many files to convert at the same time, for this run.
- `convert --dry-run`: prints the files a conversion would write, without converting.

### Changed
- `convert` prints the produced files on stdout (one per line) instead of stderr.
- No desktop notifications when run from a terminal or with `--json`.

## 0.1.2 — 2026-11-06

### Fixed
- Linux (Dolphin): **Configure presets…** in the right-click menu opened nothing. It now opens the settings window, once, however many files are selected.

### Changed
- The settings window opens faster and uses less memory.
- Smaller downloads: macOS 7.8 MB instead of 11.3 MB, Linux .deb 4.5 MB instead of 6.0 MB, .tar.gz 6.5 MB instead of 8.5 MB, Windows 59.6 MB instead of 61.2 MB.
- The settings window shows the File Converter icon.
- **Restore defaults** sits apart from **Save**, so it is harder to click by mistake.

### Added
- Search box above the preset list.
- Save with Ctrl+S (⌘S on macOS).
- New, copied and moved presets scroll into view.

## 0.1.1 — 2026-11-05

### Changed
- Windows installer is half the size: 61 MB instead of 124 MB. It now only includes the ImageMagick program File Converter uses.
- macOS: install `ffmpeg-full` from Homebrew. The plain `ffmpeg` package cannot make WebM, OGG and OGV files.

### Added
- The app now warns you when your ffmpeg is missing something the presets need.
- Every installer is tested automatically before a release: install, add the menu, convert files, uninstall.

### Fixed
- PDF to PNG: pages are always named `name-1.png`, `name-2.png`, … even when `name.png` already exists.

## 0.1.0 — 2026-11-05

First release.

- Right-click menu on Windows (Explorer), Linux (Dolphin and Files/Nautilus) and macOS (Finder Quick Action).
- 73 ready-made presets from the original FileConverter: video, audio, images, PDF and Office documents, plus scale, rotate and speed/pitch presets.
- Settings window to add, change and reorder presets, choose file types and conversion quality.
- Several files are converted at the same time, with a notification when done.
- Never overwrites a file: `video.mp4` becomes `video (2).mp4`.
- Optional: move the original file to a "Conversion Archive" folder, or delete it, after conversion.
- Installers: Windows setup, macOS app (.dmg), Linux .deb and .tar.gz.
