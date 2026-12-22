<div align="center">

<img src="src-tauri/icons/128x128.png" alt="Mewsenger" width="96" height="96" />

# Mewsenger

**A fast, native Windows desktop client for Messenger: multiple accounts, native notifications, floating chat heads and privacy tools.**

[![Release](https://img.shields.io/github/v/release/mewisme/mewsenger?label=release)](https://github.com/mewisme/mewsenger/releases/latest)
[![Verify](https://img.shields.io/github/actions/workflow/status/mewisme/mewsenger/build.yml?branch=main&label=verify)](https://github.com/mewisme/mewsenger/actions/workflows/build.yml)
[![License: MIT](https://img.shields.io/badge/license-MIT-blue.svg)](LICENSE)
![Platform](https://img.shields.io/badge/platform-Windows-0078D6)
![Built with Tauri](https://img.shields.io/badge/built%20with-Tauri%202-24C8DB)

[Download](https://github.com/mewisme/mewsenger/releases/latest) · [Report an issue](https://github.com/mewisme/mewsenger/issues) · [Changelog](CHANGELOG.md) · [Connect an agent](docs/MCP.md)

</div>

Mewsenger wraps the Messenger web app in a small native shell built with [Tauri 2](https://tauri.app). The real site loads in a WebView, and injected scripts add what a browser tab lacks: accounts as tabs, Windows toasts, an unread badge, chat heads, shortcuts and privacy switches.

It never reimplements the protocol. There is no proxy, no extra server and no private API; everything goes through the page itself.

## Contents

- [Features](#features)
- [Install](#install)
- [Usage](#usage)
- [Build from source](#build-from-source)
- [Architecture](#architecture)
- [Known limitations](#known-limitations)
- [Contributing](#contributing)
- [License](#license)

## Features

| Area | What you get |
|---|---|
| **Accounts** | Any number of signed-in accounts as browser-style tabs, each with an isolated login. Drag to reorder, `Ctrl+W` to close. A tab that never signed in is deleted with its profile. |
| **Notifications** | Native Windows toasts (message preview optional), in-app tab alerts, unread count on the taskbar icon and tray tooltip, per account and in total. Clicking a toast opens that chat; reading it elsewhere clears the toast. |
| **Chat heads** | Floating bubbles for unread chats while the app is not in front, with a new-message preview, per-chat unread counts and a phone-sized chat panel beside them. |
| **Privacy** | Hide that you are typing. Stay unseen while you are away. Replace pictures with initials, or cover names, messages and photos for screen sharing. Usage and error events are opt-in (see [Diagnostics](#diagnostics)). |
| **Comfort** | Light, dark or system theme that reaches Messenger itself. English and Vietnamese UI. Message translation (Google Translate, opt-in). Resizable panes, photo zoom, double-click to reply, spell check switch, right-click save for attachments. |
| **Reliability** | Idle tabs give memory back; a stuck or sleeping page reloads itself; top chats are preloaded. |
| **Desktop** | Tray menu, global show/hide shortcut, launch at login, restore where you left off, animations that follow Windows or your own choice. |
| **Agents** | Optional local [MCP server](docs/MCP.md) so an AI agent can read state, open chats and, if allowed, send messages. Every permission is off until you switch it on. |
| **Updates** | Signed updates from GitHub Releases: manual, notify, install on exit or install now, on a schedule from hourly to monthly. |

## Install

Download from [Releases](https://github.com/mewisme/mewsenger/releases/latest):

| File | Use |
|---|---|
| `Mewsenger_x.y.z_x64-setup.exe` | Installer (recommended, updates itself) |
| `Mewsenger_x.y.z_x64_en-US.msi` | MSI installer |
| `Mewsenger-windows-portable.exe` | Runs from any folder, does not self-update |

**Requirements:** Windows 10 or 11 with the WebView2 runtime (included in current Windows).

> [!NOTE]
> Builds are not signed with a Windows code-signing certificate, so SmartScreen may warn on first launch. Update packages are signed with the project's updater key.

## Usage

Closing the window quits the app unless **Close button hides to tray** is on. Double-click the tray icon to open the window. Settings open as a tab beside your accounts.

| Shortcut | Action |
|---|---|
| `Ctrl+K` | Search chats |
| `Ctrl+Shift+N` | New message |
| `Ctrl+1` … `Ctrl+9` | Open the Nth chat |
| `Ctrl+Alt+Up` / `Down`, `Ctrl+Shift+[` / `]` | Previous or next chat |
| `Ctrl+T` / `Ctrl+W` | New account tab menu / close tab |
| `Ctrl+Tab` / `Ctrl+Shift+Tab` | Next or previous tab |
| `Ctrl` + wheel, double-click | Zoom a photo in the viewer |
| Global shortcut (off by default; `Ctrl+Shift+M`, `Ctrl+Alt+M` or `Ctrl+Shift+Space`) | Show or hide Mewsenger from anywhere |

Settings cover language and theme, window behavior, chat heads, launch at login, privacy switches, accounts, notifications, agents, updates and About.

### Diagnostics

Mewsenger keeps a small local log (addresses, paths and long ids removed). Nothing leaves your computer unless you choose to:

- **Events** (off until you allow them): app version, operating system, error codes and a random install id. Never messages, names, links or files. The storage provider keeps them for 3 months.
- **Report a problem** (About tab): shows every file first, then saves it or, in release builds, sends it. Sent reports are deleted after about 90 days.

## Build from source

**Requirements:** Node.js 24+, pnpm (version pinned in `package.json`), stable Rust, Microsoft C++ Build Tools.

```shell
git clone https://github.com/mewisme/mewsenger.git
cd mewsenger
pnpm install
pnpm app-dev                                   # tauri dev; local UI on port 14871
pnpm tauri build                               # installers in src-tauri/target/release/bundle
pnpm tauri build --no-bundle -- --features portable   # portable executable
```

Use `pnpm tauri build --no-bundle` for a plain exe; a bare `cargo build --release` embeds the dev URL and leaves local views blank.

### Checks

```shell
pnpm test                # page script (node:vm) and React UI (jsdom)
pnpm build               # tsc && vite build
pnpm version:check       # npm, Tauri, Cargo and Cargo.lock agree
cd src-tauri && cargo test --locked --lib && cargo fmt --check
```

CI runs the same on Windows and macOS for every push and pull request. Interactive checks (signed-in chats, toasts, the title bar) need a real desktop; `scripts/verify-windows-shell.ps1` drives the shell through UI Automation.

### Releasing

1. Bump the version in `package.json`, `src-tauri/tauri.conf.json` and `src-tauri/Cargo.toml`; run `cargo metadata --offline --no-deps` in `src-tauri` to refresh `Cargo.lock`.
2. Run `pnpm changelog`, then `pnpm version:check`. Commit both.
3. Push `main` and tag `vX.Y.Z`. The *Release desktop* workflow builds signed installers, `latest.json` and the portable exe into a **draft** release.
4. Publish the draft. Installed apps find it through `releases/latest/download/latest.json`.

The updater public key is in `src-tauri/tauri.release.conf.json`; the private key is the repository secret `TAURI_SIGNING_PRIVATE_KEY`. Rotating it forces a manual reinstall for existing users.

## Architecture

- **Shell (Rust, `src-tauri/`)**: one main window with separate WebViews: a local React title bar and one Messenger page per open tab. Each extra account has its own WebView2 profile. Modules cover accounts, notifications, toasts, chat heads and panel, downloads, updater, MCP and preferences.
- **Page script (`src-tauri/src/inject/`)**: plain JS parts joined at build time and injected into the Messenger page. They read the page's own modules and DOM for unread state, notifications, privacy features and layout. See the [inject README](src-tauri/src/inject/README.md).
- **Local UI (`src/`)**: React 19, Tailwind 4 and shadcn/ui for the title bar, tab menu and Settings, in English and Vietnamese.
- **Safety**: each local view gets only the commands it needs (`src-tauri/capabilities/`); the Messenger page may call one bounded notification command; the origin is a single compile-time profile in `src-tauri/site.json`.

## Known limitations

- Messenger changes its page often. Features that read its internals (unread counts, typing filter, theme) fail safe and leave the page alone when a hook stops matching, but may need an update.
- No upload or download percentage: WebView2 offers no official callback.
- Tray menu and notification text are English only.
- Quick reply from a toast is implemented but disabled until verified against a live session.
- Windows is the supported platform. macOS builds in CI but is untested.

## Contributing

Issues and pull requests are welcome. Run the checks above first and use [Conventional Commits](https://www.conventionalcommits.org) (`feat(scope): subject`); the changelog is generated from them.

## License

[MIT](LICENSE) © Mew. Mewsenger is an independent project, not affiliated with or endorsed by Meta. Messenger is a trademark of Meta Platforms, Inc.
