# Repository Guidelines

## Project Overview
Mewsenger: Windows-first Tauri 2 desktop client wrapping Messenger Web (multi-account, native toasts, tray, privacy tools, signed auto-update). It never reimplements the protocol: the real site loads in a WebView and injected JS adds features. Repo `mewisme/mewsenger`, id `com.mew.mewsenger`, exe `mewsenger.exe`. UI is React 19 + Tailwind 4 + shadcn (Radix); backend is Rust.

## Architecture & Data Flow
- **Separate WebViews per window, no iframes**: local title bar (React, `?view=titlebar`), remote Messenger (one per open account tab), local status/settings/tab-menu views. Each view gets its own IPC scope in `src-tauri/capabilities/{titlebar,settings,tabmenu,messenger-notifications}.json`. Remote pages may only call `notification_event`; Rust commands re-check the caller with `view_of(&webview, &[LocalKind::...])` / `tab_views`.
- **Page script**: `src-tauri/src/inject/NN-*.js` are joined in file-name order by `src-tauri/build.rs` into one IIFE (`OUT_DIR/inject.js`, `INJECT_SCRIPT` in `lib.rs`). Parts share scope; top-level `return` ends the whole script; `00-guard.js` bails outside the allowed origin. Pick a number to slot between existing parts. `src-tauri/src/tests/inject-source.mjs` repeats the same join for tests; keep the two wrappers identical.
- **Site profile**: `src-tauri/site.json` is the single compile-time origin config, parsed by `site.rs` (`site::current()`), injected as `window.__MEW_SITE__` before page scripts (JS fails closed without it). Changing origin means editing `site.json` AND `capabilities/messenger-notifications.json` (a test guards drift).
- **Facebook internals**: `30-fb-modules.js` wraps `window.__d` to `patch`/`rewrite` Facebook modules by name (blob scripts, since eval is forbidden); `32-fb-data.js`, `34-fb-notification-hooks.js`, `86-theme.js` build on it. Hooks must degrade silently (state `shape-mismatch`/`no-match`).
- **Notifications flow**: page JS (`40-notifications.js`, `50-unread.js`, `54-unread-sync.js`) -> `notification_event` IPC -> `notifications.rs` (validates, dedups, trusted hosts, thread URL) -> `toast.rs` (WinRT, AUMID registered by `appid.rs`). `QUICK_REPLY` const stays false until live-verified.
- **Accounts**: `accounts.rs` owns `Config` (`active`, `open` tabs, accounts `a1`, `a2`…) persisted as `accounts.json`; changes go through `mutate()` then `announce()` (event `accounts-changed` to settings/titlebar). `a1` uses the default WebView2 profile, others have their own profile dir. Closing a tab keeps the login; removing the account deletes it.
- **Shell/prefs**: `shell.rs` builds windows/tabs/overlay settings; `prefs.rs` (`preferences.json`) is the single setter and keeps the tray in sync; `desktop.rs` tray/menus; `links.rs` + `10-links.js` in-app vs external link rules (duplicated logic, change both); `downloads.rs`, `updater.rs`, `diagnostics.rs`, `migrate.rs` (old `com.mew.messenger` dirs).
- **Diagnostics**: `logging.rs` (local log, redaction, panic hook, unclean exit), `health.rs` (WebView2 failures, page reports, panel flaps), `telemetry.rs` (opt-in events), `report.rs` (consent, report zip, send/save). See "Logging".
- **Frontend**: `src/main.tsx` -> `src/ui/*` picks a view from the query string; `src/i18n/{en,vi}.ts` (language in localStorage `mew-language`); `src/lib/theme.ts`. Messenger's own dark mode is driven via `86-theme.js` (values `ENABLED/DISABLED/USE_SYSTEM`) plus WebView2 `PreferredColorScheme`.

## Key Directories
- `src/` React views, `src/components/ui` shadcn primitives (see `components.json`), `src/i18n`, `src/lib`.
- `src-tauri/src/` Rust modules; `inject/` page script parts; `tests/` JS tests for inject parts and Rust-facing contracts.
- `src-tauri/capabilities/`, `permissions/`: per-view IPC scopes.
- `scripts/` changelog, release manifest, version check, `verify-windows-shell.ps1`.
- `docs/` `ROADMAP.md` (Vietnamese), `probes/`, `checklists/`. `.github/workflows/` `build.yml` (verify), `release.yml` (draft release).

## Development Commands
- `pnpm install`; `pnpm dev` (vite, port 14871); `pnpm app-dev` (tauri dev, rebuilds on `src-tauri` and inject changes).
- `pnpm build` (`tsc && vite build`); `pnpm test` (vitest run); `pnpm test:coverage`; `pnpm version:check`; `pnpm changelog`.
- Rust: `cd src-tauri && cargo test --locked --lib`.
- Real exe: `pnpm tauri build --no-bundle`. Plain `cargo build --release` embeds the dev URL (blank local views). If the user's `target\release\mewsenger.exe` is running, build with `CARGO_TARGET_DIR=src-tauri/target-preview` and delete it afterwards. Single-instance blocks a second launch: ask before stopping a user instance.
- Live testing: run with `WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS=--remote-debugging-port=0`, read `%LOCALAPPDATA%/com.mew.mewsenger/EBWebView/DevToolsActivePort` (non-default accounts have their own port under `accounts/<id>/EBWebView/`). Back up and restore `%APPDATA%/com.mew.mewsenger/{accounts,preferences}.json`. Delete screenshots (private chats).

## Code Conventions & Common Patterns
- Conventional Commits (the changelog is generated from them). Commit verified pieces separately; never push, tag or release unprompted. No task-management terms in source, comments, tests or commits.
- Rust: `Result<_, String>` from `#[tauri::command]`s, doc comments explain why; state is persisted JSON with `from_json` falling back to `Default` on anything invalid; serde `#[serde(default)]`.
- Injected JS: plain ES in a shared scope, defensive try/catch, validate every id (`validId`) and host before IPC; no backticks inside JS template strings generated by scripts (`scripts/changelog.mjs`).
- TS: path alias `@/` = `src/`; shadcn components in `src/components/ui`; UI strings go through i18n in both `en.ts` and `vi.ts`.
- Status-bar WebView is only 36px tall: tooltips must be `side="left"`, single line.
- `.cm/` plans are managed externally; do not edit. `docs/ROADMAP.md` is editable.

## Logging
Every feature must leave a trace a bug report can be read from. The log is `%LOCALAPPDATA%/com.mew.mewsenger/logs/mewsenger.log` (two files of 512 KB); it is sent with reports, so keep it small and free of anything personal.
- **Never log** message text, names, chat or account titles, thread or message ids, URLs, file names or paths, tokens, or a panic or script error message. Account ids (`a1`), view labels, enum values, counts and fixed codes are fine. `logging::redact` is a safety net, not permission.
- **Commands** are logged by the `invoke_handler` wrapper in `lib.rs` (`command <name> from <view>`). Reads (`get_*`, `list_*`) and per-message traffic are left out in `logging::command`; add to that list only for something called continuously.
- **Views** call `invoke` from `@/lib/ipc`, never from `@tauri-apps/api/core`: it logs refused commands. `main.tsx` logs uncaught, promise and React render errors through `log_view_error`.
- **Background features** (tray, updater, downloads, panel, heads, presence, MCP, notifications) say what they did with `log::info!` at the point where it happens, and `log::warn!` with the reason when it fails. Do not ignore a `Result` that the user would notice failing.
- **Failures worth counting** also go through `telemetry::record` (logs locally, sends only with consent; once per distinct event per run).
- **Messenger page parts** cannot write the log. Where a part catches an error that costs the user a feature, call `pageFailed('<feature>', error)` (`22-ipc.js`) and add the feature to `FEATURES` in `health.rs`; hooks and DOM probes report through `30-fb-modules.js` and `99-diagnostics.js`. Only the error's name leaves the page.
- A new local view needs `allow-log-view-error` in its capability.

## Motion
- Animation must stay smooth; "off rather than janky": if an effect cannot hold its frame budget, turn it off and say so.
- Animate only `transform` and `opacity`. Never width, height, top/left or box-shadow.
- `motion` preference (`prefs.rs`, `motion.rs`): `reduce` or `full`; unset follows Windows "Animation effects". Views read it from `data-motion` on `<html>` (`src/lib/motion.ts`), Messenger pages from `data-mew-motion` (`inject/27-motion.js`). Do not use `prefers-reduced-motion`: an in-app choice must win both ways. Use the `motion-safe:` / `motion-reduce:` Tailwind variants.
- In `reduce` nothing moves or scales; at most an ~80ms fade (`--motion-fade`). Tokens: `--motion-fast` 120ms, `--motion-base` 180ms, `--ease-out`.
- Native window motion (chat heads glide) is time-based and paced per frame with `motion::next_frame()`; `reduce` jumps to the end.

## Important Files
`src-tauri/src/lib.rs` (setup, plugins, popups), `shell.rs`, `accounts.rs`, `notifications.rs`, `prefs.rs`, `site.rs`, `src-tauri/site.json`, `src-tauri/build.rs`, `src-tauri/tauri.conf.json`, `tauri.release.conf.json` (updater pubkey), `src/ui/app.tsx`, `vitest.config.ts`.

## Runtime/Tooling Preferences
pnpm (workspace) + Node, Vite, TypeScript, Rust stable (edition 2021), Tauri CLI 2.x, WebView2. Releases: bump version by hand in `package.json`, `src-tauri/tauri.conf.json`, `src-tauri/Cargo.toml` (separate `sed -i` per file), `cargo metadata --offline --no-deps` in `src-tauri` for Cargo.lock, then `pnpm changelog` and `pnpm version:check`, commit with CHANGELOG.md, push main and tag `vX.Y.Z`; CI builds a DRAFT, publish with `gh release edit vX.Y.Z --draft=false --latest`. Updater key `~/.tauri/mewsenger.key`. See the `mewsenger-release` skill.

## Testing & QA
- Vitest (`vitest.config.ts`) runs `src-tauri/src/**/*.test.mjs`, `scripts/**/*.test.mjs`, `src/**/*.test.{ts,tsx}` (jsdom-style via testing-library for React).
- Inject parts are tested by evaluating the joined script in `node:vm` with fakes (`fake-element.mjs`, `listeners.mjs`); spread vm-realm arrays/objects before `assert.deepEqual`; passing `undefined` re-applies defaults, use `null` for "absent". Coverage only instruments `src/**/*.{ts,tsx}`.
- Rust unit tests live inline (`#[cfg(test)]`) in modules; `ipc-surface.test.mjs` pins the IPC surface, so update it when adding commands.
- Windows GUI checks: `scripts/verify-windows-shell.ps1`; CI `build.yml` verifies on Windows.


<!-- CODEGRAPH_START -->
## CodeGraph

In repositories indexed by CodeGraph (a `.codegraph/` directory exists at the repo root), reach for it BEFORE grep/find or reading files when you need to understand or locate code:

- **MCP tool** (when available): `codegraph_explore` answers most code questions in one call — the relevant symbols' verbatim source plus the call paths between them, including dynamic-dispatch hops grep can't follow. Name a file or symbol in the query to read its current line-numbered source. If it's listed but deferred, load it by name via tool search.
- **Shell** (always works): `codegraph explore "<symbol names or question>"` prints the same output.

If there is no `.codegraph/` directory, skip CodeGraph entirely — indexing is the user's decision.
<!-- CODEGRAPH_END -->
