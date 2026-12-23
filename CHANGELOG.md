# Changelog

Generated from the commit history by pnpm changelog when a release is prepared.

## [0.5.2](https://github.com/mewisme/mewsenger/compare/v0.5.1...v0.5.2) - 2026-12-23

### Bug fixes

- **heads:** one click on a head closes the chat panel instead of reopening it ([359d9ad](https://github.com/mewisme/mewsenger/commit/359d9ad))

## [0.5.1](https://github.com/mewisme/mewsenger/compare/v0.5.0...v0.5.1) - 2026-12-22

### Features

- **diagnostics:** errors from the app, its views and Messenger page features are now written to the log that goes with a report ([29ff981](https://github.com/mewisme/mewsenger/commit/29ff981), [e39ce61](https://github.com/mewisme/mewsenger/commit/e39ce61))

### Bug fixes

- **heads:** the chat panel no longer closes by itself when its own views pass the focus ([2ff70c6](https://github.com/mewisme/mewsenger/commit/2ff70c6))

## [0.5.0](https://github.com/mewisme/mewsenger/compare/v0.4.1...v0.5.0) - 2026-12-22

### Features

- **diagnostics:** report broken page hooks, lost selectors and reloads ([2f6f882](https://github.com/mewisme/mewsenger/commit/2f6f882))
- **diagnostics:** add local log, opt-in events and a support report ([952299f](https://github.com/mewisme/mewsenger/commit/952299f))

### Bug fixes

- **diagnostics:** keep report entries within 512 KiB and compress them harder ([1943dfd](https://github.com/mewisme/mewsenger/commit/1943dfd))

### Maintenance

- require the report addresses for release builds ([dec71e3](https://github.com/mewisme/mewsenger/commit/dec71e3))

## [0.4.1](https://github.com/mewisme/mewsenger/compare/v0.4.0...v0.4.1) - 2026-12-22

### Bug fixes

- **heads:** a press that already acted is not acted on again, and the close button no longer stays after a click ([088d506](https://github.com/mewisme/mewsenger/commit/088d506))

### Documentation

- **inject:** list the page script parts that were missing ([6fab7fd](https://github.com/mewisme/mewsenger/commit/6fab7fd))
- **readme:** rewrite and cover chat heads, translate, hotkey and update modes ([f6c88d8](https://github.com/mewisme/mewsenger/commit/f6c88d8))

### Maintenance

- verify on Windows only ([deb421e](https://github.com/mewisme/mewsenger/commit/deb421e))

## [0.4.0](https://github.com/mewisme/mewsenger/compare/v0.3.0...v0.4.0) - 2026-12-21

### Features

- **updates:** choose what happens when an update is found (manual, notify, install on exit, install now) ([e0622d1](https://github.com/mewisme/mewsenger/commit/e0622d1))
- **downloads:** right-click a CDN file to save it through a save dialog ([3ed170e](https://github.com/mewisme/mewsenger/commit/3ed170e))
- start where the app was left (window, chat heads or tray) ([bf64d39](https://github.com/mewisme/mewsenger/commit/bf64d39))
- **panel:** the bar says the app's name while the chat list shows ([2ebe71b](https://github.com/mewisme/mewsenger/commit/2ebe71b))
- **heads:** open a chat in a phone-sized panel beside the heads ([8890026](https://github.com/mewisme/mewsenger/commit/8890026))
- **heads:** show a new message beside its head and the sender's picture ([0fb739d](https://github.com/mewisme/mewsenger/commit/0fb739d))
- **heads:** count unread messages per chat and name a group's sender ([e9b0295](https://github.com/mewisme/mewsenger/commit/e9b0295))
- **notifications:** draw the taskbar badge in the Windows accent colour ([c30a4ab](https://github.com/mewisme/mewsenger/commit/c30a4ab))
- **tabs:** ring a tab that has a message with the chat heads' ring ([d31fef6](https://github.com/mewisme/mewsenger/commit/d31fef6))
- **motion:** add an animations setting and time-based chat head glide ([7641637](https://github.com/mewisme/mewsenger/commit/7641637))
- **translate:** translate message text with Google Translate ([15c0204](https://github.com/mewisme/mewsenger/commit/15c0204))
- **ui:** draw groups without a cover as a colored letter tile ([827e58f](https://github.com/mewisme/mewsenger/commit/827e58f))

### Bug fixes

- close the panel through its page on Alt+F4, cap downloads, keyboard-open heads ([b7ac9c5](https://github.com/mewisme/mewsenger/commit/b7ac9c5))
- review findings in downloads, translate, previews, panel move and notifications ([bda4ae8](https://github.com/mewisme/mewsenger/commit/bda4ae8))
- **downloads:** the save menu item fills its menu ([3350eae](https://github.com/mewisme/mewsenger/commit/3350eae))
- **downloads:** keep the page's menu styles off the save menu ([0205288](https://github.com/mewisme/mewsenger/commit/0205288))
- **downloads:** offer the save item for attachments on cdn.fbsbx.com ([c2580bc](https://github.com/mewisme/mewsenger/commit/c2580bc))
- **panel:** the page ends at the panel's edge while a dialog is open ([191990c](https://github.com/mewisme/mewsenger/commit/191990c))
- **panel:** drop the dialog frame rule; the page overhang is the only bottom fix ([ce1523a](https://github.com/mewisme/mewsenger/commit/ce1523a))
- **panel:** the chat card has no margin on any side ([fc66164](https://github.com/mewisme/mewsenger/commit/fc66164))
- **panel:** the page is the panel's height; the conversation gets all of it ([604522f](https://github.com/mewisme/mewsenger/commit/604522f))
- **panel:** dialogs end where the visible panel ends ([36b272a](https://github.com/mewisme/mewsenger/commit/36b272a))
- **panel:** keep the details pane the info button opens instead of hiding it ([430d206](https://github.com/mewisme/mewsenger/commit/430d206))
- **panel:** the head and title follow the chat picked inside the panel ([b186824](https://github.com/mewisme/mewsenger/commit/b186824))
- **panel:** remove the left margin of the chat list the back arrow opens ([effd7eb](https://github.com/mewisme/mewsenger/commit/effd7eb))
- **panel:** hide the back arrow, which only shows a chat list the panel has no room for ([7f30a72](https://github.com/mewisme/mewsenger/commit/7f30a72))
- **panel:** stay on the chat when Messenger's back arrow opens the chat list ([ae0be54](https://github.com/mewisme/mewsenger/commit/ae0be54))
- **panel:** hide the empty strip under the conversation and close an open photo ([d8d7080](https://github.com/mewisme/mewsenger/commit/d8d7080))
- **panel:** remove the spacing around the conversation on every level ([bef3be3](https://github.com/mewisme/mewsenger/commit/bef3be3))
- **heads:** show the bubble that brings the window back only when no chat is unread ([4d76970](https://github.com/mewisme/mewsenger/commit/4d76970))
- **panel:** wait for the old panel to close before opening another ([9eb9d21](https://github.com/mewisme/mewsenger/commit/9eb9d21))
- **motion:** treat DwmFlush as slow only after three slow waits in a row ([b3a0583](https://github.com/mewisme/mewsenger/commit/b3a0583))
- **motion:** pace the heads glide by the clock when DwmFlush is not a frame clock ([eedb703](https://github.com/mewisme/mewsenger/commit/eedb703))
- **heads:** drop the length limit on chat picture addresses ([801adc4](https://github.com/mewisme/mewsenger/commit/801adc4))
- **heads:** keep chat head pictures instead of falling back to letters ([4870c22](https://github.com/mewisme/mewsenger/commit/4870c22))
- **translate:** restore the capability file's permission list ([c18d381](https://github.com/mewisme/mewsenger/commit/c18d381))
- **translate:** repair the capability file ([dd62f1b](https://github.com/mewisme/mewsenger/commit/dd62f1b))

### Maintenance

- **heads:** settle state between timers in the bubble tests ([ac63600](https://github.com/mewisme/mewsenger/commit/ac63600))
- **downloads:** round the save menu to match Messenger's menus ([9691419](https://github.com/mewisme/mewsenger/commit/9691419))

### Other changes

- Revert "fix(panel): the page is the panel's height; the conversation gets all of it" ([0491f08](https://github.com/mewisme/mewsenger/commit/0491f08))
- Revert "fix(panel): the chat card has no margin on any side" ([1060716](https://github.com/mewisme/mewsenger/commit/1060716))
- Revert "fix(panel): stay on the chat when Messenger's back arrow opens the chat list" ([72269c6](https://github.com/mewisme/mewsenger/commit/72269c6))
- Revert "fix(panel): hide the back arrow, which only shows a chat list the panel has no room for" ([c9c991a](https://github.com/mewisme/mewsenger/commit/c9c991a))

## [0.3.0](https://github.com/mewisme/mewsenger/compare/v0.2.2...v0.3.0) - 2026-12-19

### Features

- **mcp:** more tools, resources, prompts and live updates ([9d8d438](https://github.com/mewisme/mewsenger/commit/9d8d438))
- **mcp:** stream subscriptions through the stdio bridge ([4f7aa99](https://github.com/mewisme/mewsenger/commit/4f7aa99))
- **mcp:** chat and message actions in the page bridge ([d73e8dc](https://github.com/mewisme/mewsenger/commit/d73e8dc))
- show the chat last open in the last used tab as the main bubble ([97c99ee](https://github.com/mewisme/mewsenger/commit/97c99ee))
- dock the chat heads to the nearer screen side and keep them on screen ([aebc5b5](https://github.com/mewisme/mewsenger/commit/aebc5b5))
- **chat-heads:** recent flyout list, close into chat heads, ring colours and last-chat bubble ([d854d38](https://github.com/mewisme/mewsenger/commit/d854d38))
- **avatar:** solid avatars and the app icon for groups without a picture ([c9e0513](https://github.com/mewisme/mewsenger/commit/c9e0513))
- **mcp:** local MCP server with permission tiers and stdio entry ([5559399](https://github.com/mewisme/mewsenger/commit/5559399))
- **mcp:** Agents tab in Settings ([b947851](https://github.com/mewisme/mewsenger/commit/b947851))
- **mcp:** page bridge for agent requests ([8448d8f](https://github.com/mewisme/mewsenger/commit/8448d8f))

### Bug fixes

- **downloads:** add the download helpers the MCP tools call ([27e8109](https://github.com/mewisme/mewsenger/commit/27e8109))
- send chat pictures drawn by the page and find the person in encrypted chats ([785f032](https://github.com/mewisme/mewsenger/commit/785f032))
- open toast conversations without reloading the page ([b725560](https://github.com/mewisme/mewsenger/commit/b725560))

### Refactoring

- remove the tray flyout ([6cfadae](https://github.com/mewisme/mewsenger/commit/6cfadae))

### Documentation

- put the Agents section after Comfort in the README ([01b5357](https://github.com/mewisme/mewsenger/commit/01b5357))
- **mcp:** guide for connecting an agent, and the new tools ([08d36f1](https://github.com/mewisme/mewsenger/commit/08d36f1))
- add repository guidelines to AGENTS.md ([7bed6cb](https://github.com/mewisme/mewsenger/commit/7bed6cb))

### Maintenance

- track docs and ignore native client experiments ([b21dd22](https://github.com/mewisme/mewsenger/commit/b21dd22))
- add generated select_settings permission ([bd72dda](https://github.com/mewisme/mewsenger/commit/bd72dda))

## [0.2.2](https://github.com/mewisme/mewsenger/compare/v0.2.1...v0.2.2) - 2026-11-22

### Features

- **chat:** focus the message box when a chat is clicked ([aec3944](https://github.com/mewisme/mewsenger/commit/aec3944))

### Bug fixes

- **chat:** focus the message box on the first click too ([3b7d746](https://github.com/mewisme/mewsenger/commit/3b7d746))
- **badge:** use a clearer 5x7 digit font on a larger disc ([bfbeba2](https://github.com/mewisme/mewsenger/commit/bfbeba2))
- **release:** repair the changelog header string ([f6e67db](https://github.com/mewisme/mewsenger/commit/f6e67db))
- **badge:** draw a smaller taskbar badge with smooth edges ([6b28fac](https://github.com/mewisme/mewsenger/commit/6b28fac))

### Maintenance

- **release:** write the changelog before tagging, not from CI ([c0e76f7](https://github.com/mewisme/mewsenger/commit/c0e76f7))

## [0.2.1](https://github.com/mewisme/mewsenger/compare/v0.2.0...v0.2.1) - 2026-11-22

### Features

- **tabs:** keep Settings open behind other tabs, shrink tabs to icons ([deae2dd](https://github.com/mewisme/mewsenger/commit/deae2dd))
- **chat:** fill screens wider than the page cap ([6bfab94](https://github.com/mewisme/mewsenger/commit/6bfab94))
- **theme:** drive Messenger's own appearance setting ([f0879cb](https://github.com/mewisme/mewsenger/commit/f0879cb))
- **settings:** show settings as a title bar tab ([bfcd74f](https://github.com/mewisme/mewsenger/commit/bfcd74f))
- **ui:** i18n and a redesigned settings window ([511f856](https://github.com/mewisme/mewsenger/commit/511f856))
- **settings:** auto updates, close to tray, theme sync, gear toggle ([248a463](https://github.com/mewisme/mewsenger/commit/248a463))
- **accounts:** discard unsigned tabs and lift the account limit ([74f7428](https://github.com/mewisme/mewsenger/commit/74f7428))

### Bug fixes

- **cargo:** drop the homepage that repeats the repository ([94abb68](https://github.com/mewisme/mewsenger/commit/94abb68))
- **tabs:** ignore a click on the tab already shown ([a2d7d55](https://github.com/mewisme/mewsenger/commit/a2d7d55))
- **theme:** set the preferred color scheme on every webview ([e34f5d0](https://github.com/mewisme/mewsenger/commit/e34f5d0))

### Refactoring

- **tray:** keep open, accounts, settings and quit ([848b7e4](https://github.com/mewisme/mewsenger/commit/848b7e4))

### Documentation

- **readme:** rewrite for the current app ([915294c](https://github.com/mewisme/mewsenger/commit/915294c))

### Maintenance

- **release:** generate the changelog from commits at release ([c43b011](https://github.com/mewisme/mewsenger/commit/c43b011))
- **repo:** add package, bundle and issue template metadata ([54070c1](https://github.com/mewisme/mewsenger/commit/54070c1))
- **permissions:** drop files of removed commands ([128e5ab](https://github.com/mewisme/mewsenger/commit/128e5ab))
- **rust:** apply cargo fmt ([8761425](https://github.com/mewisme/mewsenger/commit/8761425))

## [0.2.0](https://github.com/mewisme/mewsenger/compare/v0.1.14...v0.2.0) - 2026-11-22

### Features

- **updater:** configure the update signing key ([a8a7913](https://github.com/mewisme/mewsenger/commit/a8a7913))
- **migrate:** keep user data after the identifier change ([97761aa](https://github.com/mewisme/mewsenger/commit/97761aa))
- **chat:** resizable panes, spell check switch and context menus ([baea976](https://github.com/mewisme/mewsenger/commit/baea976))
- **chat:** load the top chats ahead of time ([da772ec](https://github.com/mewisme/mewsenger/commit/da772ec))
- **recover:** reload a Messenger page that is stuck or woke from sleep ([c79887b](https://github.com/mewisme/mewsenger/commit/c79887b))
- **accounts:** show the Messenger name and picture on tabs ([990ebcd](https://github.com/mewisme/mewsenger/commit/990ebcd))
- **privacy:** hide typing, profile pictures and message content ([e920e17](https://github.com/mewisme/mewsenger/commit/e920e17))
- **settings:** add page preferences and a theme choice ([aa1ad64](https://github.com/mewisme/mewsenger/commit/aa1ad64))
- **notifications:** raise toasts from Messenger's own notifications ([9af361e](https://github.com/mewisme/mewsenger/commit/9af361e))
- **ui:** reorder tabs by dragging and add tab shortcuts ([a43780e](https://github.com/mewisme/mewsenger/commit/a43780e))
- **ui:** replace layouts with account tabs in the title bar ([58ec8b7](https://github.com/mewisme/mewsenger/commit/58ec8b7))
- **accounts:** add single-window layout and overlay settings ([99bdf11](https://github.com/mewisme/mewsenger/commit/99bdf11))
- **accounts:** line account windows up side by side ([e53d2bb](https://github.com/mewisme/mewsenger/commit/e53d2bb))
- **notifications:** report page focus for the active account ([81df532](https://github.com/mewisme/mewsenger/commit/81df532))
- **ui:** account segments, accounts settings and split view ([2e48488](https://github.com/mewisme/mewsenger/commit/2e48488))
- **accounts:** grant account and split commands by label pattern ([e7068eb](https://github.com/mewisme/mewsenger/commit/e7068eb))
- **accounts:** per-account notification state, shell and capabilities ([2f34ccc](https://github.com/mewisme/mewsenger/commit/2f34ccc))
- **accounts:** add account model, labels and persistence ([25c3013](https://github.com/mewisme/mewsenger/commit/25c3013))
- **toast:** add WinRT toasts with per-conversation removal ([af40da2](https://github.com/mewisme/mewsenger/commit/af40da2))
- **status:** session state, downloads, update state and diagnostics ([21ba709](https://github.com/mewisme/mewsenger/commit/21ba709))
- **shortcuts:** switch chats with Ctrl+number and brackets ([e7726db](https://github.com/mewisme/mewsenger/commit/e7726db))
- **settings:** settings window, launch at login, single instance ([9aa0277](https://github.com/mewisme/mewsenger/commit/9aa0277))
- **ui:** status bar and desktop docs updates ([2b8a7fb](https://github.com/mewisme/mewsenger/commit/2b8a7fb))
- **desktop:** add site profile, toast identity and preview pref ([0178fa7](https://github.com/mewisme/mewsenger/commit/0178fa7))
- **notifications:** route valid toast clicks to conversations ([df402bc](https://github.com/mewisme/mewsenger/commit/df402bc))
- **desktop:** replace main window chrome with custom title bar ([6062764](https://github.com/mewisme/mewsenger/commit/6062764))
- **desktop:** synchronize unread status and handle live toast clicks ([fb79438](https://github.com/mewisme/mewsenger/commit/fb79438))
- **desktop:** mount isolated Messenger and local footer views ([aad4be7](https://github.com/mewisme/mewsenger/commit/aad4be7))
- **desktop:** scaffold shadcn status shell and credits ([def7d52](https://github.com/mewisme/mewsenger/commit/def7d52))
- **messenger:** native notification fallback and unread badges ([da5ba28](https://github.com/mewisme/mewsenger/commit/da5ba28))
- **messenger:** desktop controls and tray ([95d6fbd](https://github.com/mewisme/mewsenger/commit/95d6fbd))
- **messenger:** secure link navigation ([e42335a](https://github.com/mewisme/mewsenger/commit/e42335a))

### Bug fixes

- **downloads:** save photos and videos from Facebook's CDN ([e7c345e](https://github.com/mewisme/mewsenger/commit/e7c345e))
- **ui:** red hover background on the close button in dark mode ([97b01b7](https://github.com/mewisme/mewsenger/commit/97b01b7))
- **ui:** keep status bar tooltips inside the footer view ([1fb7710](https://github.com/mewisme/mewsenger/commit/1fb7710))
- **notifications:** restrict toast navigation to trusted app events ([035bf89](https://github.com/mewisme/mewsenger/commit/035bf89))
- **desktop:** restore responsive About window and bundled icons ([0e90be4](https://github.com/mewisme/mewsenger/commit/0e90be4))
- **build:** align app versions and validate package metadata ([810d1b2](https://github.com/mewisme/mewsenger/commit/810d1b2))
- **ui:** follow system light and dark appearance ([6fc3410](https://github.com/mewisme/mewsenger/commit/6fc3410))

### Refactoring

- rename the app to Mewsenger ([5226c13](https://github.com/mewisme/mewsenger/commit/5226c13))
- **inject:** split the page script into ordered parts ([8c0c58b](https://github.com/mewisme/mewsenger/commit/8c0c58b))
- **ui:** fold the status bar into the title bar ([37ae539](https://github.com/mewisme/mewsenger/commit/37ae539))
- **ui:** slim the status bar and fold About into Settings ([b7edc36](https://github.com/mewisme/mewsenger/commit/b7edc36))

### Documentation

- keep native chrome on the settings window ([85fa027](https://github.com/mewisme/mewsenger/commit/85fa027))
- settings, startup, updates, portable build and recorded evidence ([c1001ef](https://github.com/mewisme/mewsenger/commit/c1001ef))

### Maintenance

- ignore local docs and drop links to them ([b25d570](https://github.com/mewisme/mewsenger/commit/b25d570))
- **ui:** add the shadcn resizable component ([6033a10](https://github.com/mewisme/mewsenger/commit/6033a10))
- **release:** add draft-only release workflow and portable build ([3be3e42](https://github.com/mewisme/mewsenger/commit/3be3e42))
- **desktop:** add repeatable Windows shell verification ([bc212db](https://github.com/mewisme/mewsenger/commit/bc212db))
- validate desktop builds without automatic releases ([3b9df17](https://github.com/mewisme/mewsenger/commit/3b9df17))
- **messenger:** migrate suites to Vitest and add status bar checks ([8fe2fac](https://github.com/mewisme/mewsenger/commit/8fe2fac))
- **toolchain:** upgrade Tauri and pnpm dependencies ([3f29c24](https://github.com/mewisme/mewsenger/commit/3f29c24))

## [0.1.14](https://github.com/mewisme/mewsenger/compare/v0.1.1...v0.1.14) - 2026-03-15

### Bug fixes

- update GITHUB_TOKEN in build.yml to use the correct secret ([3bc8f34](https://github.com/mewisme/mewsenger/commit/3bc8f34))

### Maintenance

- update version to 0.1.14 in package.json and tauri configuration ([85d93f8](https://github.com/mewisme/mewsenger/commit/85d93f8))
- update version to 0.1.12 in package.json and tauri configuration, and update CHANGELOG.md ([18709d5](https://github.com/mewisme/mewsenger/commit/18709d5))
- update dependencies in package.json and pnpm-lock.yaml, add new Rust packages in Cargo.toml and Cargo.lock, implement opener plugin functionality in lib.rs, and clean up tauri configuration ([26e8416](https://github.com/mewisme/mewsenger/commit/26e8416))

## [0.1.1](https://github.com/mewisme/mewsenger/compare/v0.1.0...v0.1.1) - 2025-12-04

### Maintenance

- update version to 0.1.1 and reflect changes in tauri configuration and CHANGELOG.md ([235848a](https://github.com/mewisme/mewsenger/commit/235848a))
- remove update functionality and related files from the project ([416e83f](https://github.com/mewisme/mewsenger/commit/416e83f))
- update product name in tauri configuration to "Messenger" ([86a4a9d](https://github.com/mewisme/mewsenger/commit/86a4a9d))

## [0.1.0](https://github.com/mewisme/mewsenger/releases/tag/v0.1.0) - 2025-12-04

### Features

- init commit ([0c3ffe3](https://github.com/mewisme/mewsenger/commit/0c3ffe3))

### Maintenance

- add createUpdaterArtifacts option in tauri configuration ([97ca98c](https://github.com/mewisme/mewsenger/commit/97ca98c))
- update CHANGELOG.md, clean up README.md, and refactor version-upgrade.js script ([58286d9](https://github.com/mewisme/mewsenger/commit/58286d9))
- update public key in tauri configuration ([02fbbd0](https://github.com/mewisme/mewsenger/commit/02fbbd0))
- simplify build.yml by removing unnecessary target arguments for Windows and Ubuntu ([4ba1cfc](https://github.com/mewisme/mewsenger/commit/4ba1cfc))
- add CHANGELOG.md to document recent changes ([e91e4d3](https://github.com/mewisme/mewsenger/commit/e91e4d3))
- remove unused Tauri dependencies from pnpm-lock.yaml ([2de1842](https://github.com/mewisme/mewsenger/commit/2de1842))
- update version to 0.1.0 and enhance package scripts; remove app icon ([12674fe](https://github.com/mewisme/mewsenger/commit/12674fe))
- add license ([b2789bf](https://github.com/mewisme/mewsenger/commit/b2789bf))
