<div align="center">

<img src="docs/banner.svg" alt="WinCleaner" width="100%">

<br>

[![Release](https://img.shields.io/github/v/release/Jeredpoi/WinCleaner?style=for-the-badge&color=6B8DFF&labelColor=13161A)](https://github.com/Jeredpoi/WinCleaner/releases/latest)
[![CI](https://img.shields.io/github/actions/workflow/status/Jeredpoi/WinCleaner/ci.yml?branch=main&style=for-the-badge&label=CI&labelColor=13161A)](https://github.com/Jeredpoi/WinCleaner/actions/workflows/ci.yml)
![Rust](https://img.shields.io/badge/Rust-2024-E9B64A?style=for-the-badge&logo=rust&logoColor=white&labelColor=13161A)
![Windows](https://img.shields.io/badge/Windows-10%20%7C%2011-4CB5E8?style=for-the-badge&logo=windows11&logoColor=white&labelColor=13161A)
[![License](https://img.shields.io/badge/license-WSAL%20(source--available)-F27A86?style=for-the-badge&labelColor=13161A)](LICENSE)

**[Download](https://github.com/Jeredpoi/WinCleaner/releases/latest)** · **[Features](#-features)** · **[How it decides](#-how-it-decides-what-is-safe)** · **[Automation](#-automation)** · **[Build](#-build-from-source)** · **[Русский](#-по-русски)**

</div>

---

## ✨ Features

| | |
|---|---|
| 🧹 **Thorough scan** | Pick a drive or sweep the whole system: temp files, caches, crash dumps, update leftovers, recycle bin and large forgotten files — not just `%TEMP%`. |
| 🧩 **App caches** | Browsers, Discord, Slack, Teams, Steam, Epic, GPU shader caches, npm / pip / cargo / gradle and hundreds more, from a repository-hosted knowledge base. |
| 🚦 **Three trust levels** | Every finding is *High*, *Medium* or *Low*. Only verified items are ever removed without asking. |
| ♻️ **Quarantine & restore** | Deleted files can go to a quarantine first and be restored in one click. Retention period is yours to set (or turn it off). |
| 📅 **Folder rules** | “Keep videos for 3 days”, “empty Downloads\\installers after 30 days” — with live preview and strict validation. |
| ⏰ **Automation** | Task Scheduler based: auto-clean on a schedule, reminders, scan at Windows start with a toast “found 4.2 GB that can be safely deleted”. |
| ☁️ **Cloud Intelligence** | Optional. A knowledge-base *hint*, never a verdict — the app re-checks everything locally and nothing about your files leaves the PC. |
| 🎨 **Designed UI** | Dark / light / system theme, five accents, RU / EN, smooth animations (respects Windows “reduce motion”). |
| 🪶 **Light by design** | No resident process, no service. It runs, does the job, exits. |

## 🚦 How it decides what is safe

Deleting files is only fun when it is boring. WinCleaner never relies on a single opinion:

| Level | Meaning | What happens |
|:--:|---|---|
| 🟢 **High** | Verified, regenerable data (temp, caches, dumps, Microsoft's own cleanup list). | Can be removed automatically if you allow it. |
| 🟡 **Medium** | Looks like junk, but needs your consent (community lists, app caches, large files). | Shown for review, never touched by unattended runs. |
| 🔴 **Low** | Protected or unknown. “Better not delete”. | Never selected; protected locations are refused by the engine itself. |

Trust is always shown by **colour + shape + label** (circle ✓ / diamond / square 🔒), not by colour alone.

**Knowledge bases** (all matched locally, nothing is uploaded):

- 📦 **WinCleaner rules** — reviewed through pull requests, compiled into the app.
- 🗂️ **WinCleaner catalog** — [`data/catalog.txt`](data/catalog.txt): ~430 “safe” and ~150 “never delete” rules. Shipped inside the app; with Cloud Intelligence on, newer versions are fetched from this repository once a day and verified against [`data/catalog.sha256`](data/catalog.sha256) before use.
- 🪟 **Microsoft Disk Cleanup** — the handlers Windows itself registers (allow-list only).
- 👥 **Winapp2** — optional community file you provide yourself.

A catalog is a *community-grade* source: it can suggest and it can agree with others, but it **can never approve a deletion alone**.

## 🤖 Automation

WinCleaner has no background service. Everything is a normal Windows scheduled task, so it costs nothing while idle:

| Task | What it does |
|---|---|
| `WinCleaner\AutoClean` | Silent cleaning on your schedule — only *High* items and folder rules you marked “delete silently”. |
| `WinCleaner\Reminder` | A toast reminding you to clean. |
| Startup entry | Scans shortly after sign-in and shows how much can be freed (threshold configurable, can be turned off). |

## ⬇️ Install

1. Download `WinCleaner-Setup-<version>.exe` from the [latest release](https://github.com/Jeredpoi/WinCleaner/releases/latest).
2. *(Optional)* verify it — the `.sha256` file next to it holds the expected checksum:
   ```powershell
   (Get-FileHash .\WinCleaner-Setup-*.exe -Algorithm SHA256).Hash.ToLower()
   Get-Content .\WinCleaner-Setup-*.exe.sha256
   ```
   The two values must match.
3. Run the installer. It installs for your user (no administrator prompt) and offers a desktop shortcut.

**Updates are built in:** the app checks GitHub for a newer release on start (can be turned off in *Settings → Updates*), and with your consent downloads the installer, verifies its checksum and updates itself.

> The installer is not code-signed yet, so Windows SmartScreen may warn on first launch (“More info → Run anyway”). Some system locations need *Run as administrator*; the app tells you how many it skipped.

## 🛠️ Build from source

```bash
git clone https://github.com/Jeredpoi/WinCleaner
cd WinCleaner
cargo build --release      # target/release/wincleaner.exe
cargo test
```

Command line flags (used by the scheduled tasks): `--startup`, `--auto-clean`, `--remind`, `--scan` (report only, deletes nothing).

<details>
<summary><b>Under the hood</b></summary>

- Rust 2024, [egui](https://github.com/emilk/egui) / eframe with OpenGL (`glow`), `rayon` for parallel scanning, `walkdir`, `serde`.
- Single sweep over the drive with an indexed rule matcher: a lookup is a handful of hash probes, memory stays small.
- Crash-safe quarantine journal; restore never overwrites existing files.
- Retention rules refuse symlinks, protected folders and cloud-sync folders.
- Fonts: Inter and JetBrains Mono (SIL OFL), see [`assets/fonts`](assets/fonts).
- CI: fmt, clippy (`-D warnings`) and tests on Windows and Linux; every push to `main` publishes a release for the version in `Cargo.toml`.

</details>

## 📜 License

WinCleaner is **source-available, not open source**. You may read and audit the code and use the official binaries for personal, non-commercial purposes for free. Copying, redistributing and commercial use are not allowed. Read the full [WSAL v1.0](LICENSE).

---

<a id="-по-русски"></a>

## 🇷🇺 По-русски

**WinCleaner** — быстрая и аккуратная программа для очистки Windows на Rust: почти не занимает память, ничего не держит в фоне и не удаляет то, в чём не уверена.

- 🧹 Глубокий поиск мусора по диску или всей системе, кэши браузеров, Discord, игровых лаунчеров, инструментов разработчика.
- 🚦 Три уровня доверия: **высокий** (проверено, можно автоматически), **средний** (только с вашего согласия), **низкий** (защищено, лучше не трогать).
- ♻️ Карантин с восстановлением в один клик (срок хранения настраивается).
- 📅 Правила для папок («видео хранить 3 дня»), расписание автоочистки, напоминания, проверка при старте Windows с уведомлением «найдено 4,2 ГБ, можно безопасно удалить».
- ☁️ Cloud Intelligence — необязательные подсказки из баз знаний; решение всегда принимает локальная проверка, данные о ваших файлах не отправляются.

**Скачать:** [последний релиз](https://github.com/Jeredpoi/WinCleaner/releases/latest) → `WinCleaner-Setup-<версия>.exe`. Установщик предложит ярлык на рабочем столе, дальше приложение обновляется само (с вашего согласия). Рядом лежит `.sha256` — контрольная сумма для проверки целостности.

Лицензия — «исходники доступны, но не для копирования» ([WSAL](LICENSE)): читать и проверять код можно, личное некоммерческое использование бесплатно.
