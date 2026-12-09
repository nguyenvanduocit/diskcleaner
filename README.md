<p align="center">
  <img src="assets/DiskCleaner.png" width="112" alt="Disk Cleaner logo">
</p>

<h1 align="center">Disk Cleaner</h1>

<p align="center">
  Find what takes up space. Review caches, build output, Docker data, and local AI models before you clean.
</p>

<p align="center">
  <a href="https://github.com/nguyenvanduocit/diskcleaner/releases/latest">Download</a>
  · <a href="https://github.com/nguyenvanduocit/homebrew-diskcleaner">Homebrew</a>
  · <a href="https://github.com/nguyenvanduocit/diskcleaner/issues">Report an issue</a>
</p>

![Disk Cleaner overview showing disk usage and cleanup categories](assets/overview.png)

The screenshots use example data.

## Install on macOS

The downloadable build is for **Apple Silicon**. Install through Homebrew or download the ZIP from [GitHub Releases](https://github.com/nguyenvanduocit/diskcleaner/releases/latest) and move **Disk Cleaner.app** to Applications.

```sh
brew install --cask nguyenvanduocit/diskcleaner/disk-cleaner
```

The published app uses ad-hoc signing and has not been notarized. macOS Gatekeeper may block the first launch. Disk Cleaner can scan more protected folders after you grant it Full Disk Access in System Settings.

## What it finds

| Category | Examples |
| --- | --- |
| App caches and logs | Browser caches, diagnostic logs, and app caches at known locations |
| Developer tools | Xcode DerivedData, Android SDK components, and Cargo, Node.js, or Gradle caches |
| Project artifacts | `node_modules`, Cargo `target`, and Next.js `.next` builds in deep scans |
| Docker | Unused images and build cache when a Docker daemon is available |
| Local AI models | Ollama, LM Studio, Hugging Face, and LocalAI data |
| Installers | Supported installer files in Downloads and Desktop |

Open Disk Cleaner to scan. Choose a category to review its items. Click anywhere on an item row or its checkbox to select or deselect it. Use the folder button to open the item's location, then choose **Clean Selected** and review the confirmation before deleting. During cleanup, Disk Cleaner shows the current item, the number of items processed, and the space freed so far.

**Safe to Clean** marks known rebuildable data or caches. **Check First** marks items that may need to be downloaded or set up again, or could contain data you want to keep. Filesystem sizes measure allocated disk space where available. Shared blocks and Docker layers can affect the amount actually recovered.

![Disk Cleaner Projects view showing selected build artifacts and the Clean Selected button](assets/projects.png)

## Review by Claude Code

If [Claude Code](https://claude.ai/claude-code) 2.1.329 or newer is installed and logged in, Disk Cleaner asks it to review each scan through [claude-code-agent](https://github.com/nguyenvanduocit/claude-code-agent). The sidebar shows whether Claude Code was found, whether it is logged in, and how the review is going. Claude Code adds a verdict and a reason to each of the 150 largest items: safe, check, or keep. It also writes a short summary on the overview and can suggest up to 8 other places on a **Suggested** page.

The rules stay in charge. Claude Code can make an item more cautious but never less: if it says to keep an item the rules selected as safe, that item is deselected. Nothing is selected because Claude Code suggested it. Suggested places must be inside your home folder and at least two levels deep. They cannot be links, Git repositories, or your documents, photos, mail, or keys. They also cannot overlap anything already listed. Disk Cleaner measures them itself and marks them **Check First**.

The session can only read files (Read, Glob, Grep). It loads none of your Claude Code settings, hooks, plugins, or MCP servers, and it does not save the conversation. Each scan runs one review, which counts toward your Claude usage. Set `DISKCLEANER_CLAUDE=off` to turn reviews off, or set `DISKCLEANER_CLAUDE_MODEL` to choose a model other than `sonnet`.

## Telemetry

Disk Cleaner sends telemetry to the Datadog of [shadcn-rs](https://github.com/nguyenvanduocit/shadcn-rs), the UI toolkit it is built on, to help improve that toolkit. It sends the app version, OS and CPU architecture, frame timings, crashes and hangs, and what you do in the window: clicks, scrolls and keys, along with the text under them, which can include file and folder names. It never sends the screen, the clipboard or file contents. Set `GUI_TELEMETRY=off` to turn it off.

## Platform support

| Platform | Availability |
| --- | --- |
| macOS | Tested on Apple Silicon. Download or install through Homebrew. Uses batched filesystem metadata where supported. |
| Linux | Build from source. Cross-checked with Cargo for x86-64. File manager integration uses `xdg-open`. |
| Windows | Build from source. Cross-checked with Cargo for x86-64 MSVC. Uses Win32 allocation queries and opens items in Explorer. |

## Build from source

Clone both repositories into the same parent directory. Disk Cleaner uses the local `gui` and `shadcn` crates from [shadcn-rs](https://github.com/nguyenvanduocit/shadcn-rs). With Rustup installed, Cargo picks up the toolchain pinned in `rust-toolchain.toml`.

```sh
git clone https://github.com/nguyenvanduocit/shadcn-rs.git
git -C shadcn-rs checkout 856de1caa97026690ee6f34bca8da555d675ff0d
git clone https://github.com/nguyenvanduocit/diskcleaner.git
cd diskcleaner
cargo build --locked --release
```

On Linux, launch `target/release/diskcleaner`. On Windows, launch `target\release\diskcleaner.exe`. On macOS, `./install.sh` builds and installs the app bundle. The local macOS install script also enables input and frame logging for debugging under `~/Library/Logs/diskcleaner/`. The GitHub and Homebrew builds ship without that setting.

For development, run `cargo test`. The UI tests require a compatible graphics adapter. To launch a scan of a specific project directory, pass `--root <directory>` to the executable. Add `--deep` to search that directory without a depth limit.
