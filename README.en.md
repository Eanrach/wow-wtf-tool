# WTF Keeper — World of Warcraft Retail configuration toolkit

[简体中文](README.md) · **English** · [繁體中文](README.zh-TW.md) · [Русский](README.ru.md) · [Deutsch](README.de.md) · [Français](README.fr.md) · [日本語](README.ja.md) · [한국어](README.ko.md)

WTF Keeper is a portable, offline Windows application written in Rust. It audits, backs up, cleans, synchronizes and reports on the `_retail_` WTF configuration. The executable is self-contained; it does not upload data or change the registry.

## Start here

1. Close World of Warcraft and CurseForge or any other add-on manager that may write WTF files.
2. Run `WTFKeeper-i18n.exe` from the `dist` folder.
3. Confirm the `_retail_` folder and backup root. The default backup root is `%LOCALAPPDATA%\WTFKeeper\Backups`; the tool refuses the game folder, its parents, and the tool EXE folder/ancestors.
4. Choose the interface language in the top-right selector: Simplified Chinese, Traditional Chinese, English, Russian, German, French, Japanese or Korean.
5. Scan is read-only. Nothing is deleted, linked or overwritten until you check items, press the action button and confirm a second time.
6. Use **Backup & Restore** to recover individual items. Every write creates a timestamped snapshot first.

> Close the game before any write. True external file changes are detected; the tool never clicks “confirm” for you.

## Main pages

| Page | Purpose |
|---|---|
| A — Characters | Audit per-character SavedVariables, detect suspected stale character folders, back up the entire character folder and restore it. |
| P — Installed plugins | List installed plugin projects with localized TOC type/description, CurseForge link and platform entries for Newbie Box, Black Box Workshop and NetEase DD. Check projects to export only the selected ones. |
| S — Role sync | Semantic configuration sync from one source character to many targets. This is not a link and not a raw copy. |
| F — Full backup | Create one ZIP containing `Interface/`, `WTF/`, `Fonts/` and a PDF inventory generated before compression; restore a selected archive with verification. |
| B — Residual SV | Find SavedVariables belonging to removed or unknown plugins, back up by plugin and clean selectively. |
| C — Unused add-ons | Find add-ons idle longer than a configurable threshold, back up the add-on folder and its SavedVariables, then remove or restore as a unit. |
| D — Account SV sync | Link account-level SavedVariables directories with NTFS junctions, optionally write back newer settings, and restore by account. |
| Backup & Restore | Inspect every event and item; restore selected items; export Markdown, CSV or PDF with full event details. |
| Help | In-app workflow, safety notes and limits, searchable by the active language. |

## S — semantic role configuration sync

- Select one source and multiple targets. Only characters with a per-character SavedVariables folder can be targets. Buttons select all currently visible targets, clear all, or invert the visible selection.
- For each active plugin `.lua` owned by the source, copy the selected settings to each target and personalize identity tokens: `Character - Realm`, `Character-Realm`, the character name, and `Player-GUID` when both GUIDs are known.
- Replacement is single-pass and longest-token first, so a target name containing the source name is not rewritten twice. Settings match; target identity stays different.
- A target that never loaded an add-on has no `.lua` yet: the personalized source file is still created. Target-only add-on files and `.bak` files are preserved.
- For standard account-level AceDB `profileKeys`, the target character's selected profile is changed to the profile selected by the source; missing entries are inserted. Required dependencies are not Lua-executed.
- **Full backup:** before writing, the S snapshot backs up each target's entire character folder, not only `SavedVariables`. This includes `AddOns.txt`, `config-cache.*`, `chat-cache.*`, `click-bindings-cache.*`, `macros-cache.*`, layout files and nested folders. It also backs up each affected account-level mapping file. Sync only writes active `.lua` files and `profileKeys`; cached runtime files are protected by the backup, not copied from source.
- **Junction-safe:** if several account-level SavedVariables folders are junctions to the same physical folder, they are canonicalized and treated as one file: one plan, one backup, one write. This prevents false “concurrent modification” errors after D sync. A real external change still aborts and rolls back.
- **Responsive with progress:** S runs in a background thread. The GUI keeps repainting and shows the stage, counts and percentage (or an indeterminate animated bar while copying the backup). Analysis, backup, per-plugin sync, account mapping updates and read-back verification are shown. Other writes and rescans are locked until completion.
- Any write/verification failure automatically restores all target folders and mapping files from the S snapshot. Future failed manifests are marked `failed_rolled_back` or `failed_rollback_failed`.
- Limits: non-UTF-8 account-level files and non-standard encrypted/binary/private profile formats are skipped instead of guessed. Name-token replacement also changes that token in copied chat/log text. No Lua code is executed.

## F — full configuration backup

The PDF inventory is generated before the ZIP and includes included add-ons, character configuration files, per-add-on SavedVariables and fonts. The ZIP stores `Interface/…`, `WTF/…`, `Fonts/…` and `WTFKeeper_全量备份报告.pdf` under `FullBackups/WTF_Full_<timestamp>.zip`. Restore validates archive paths, extracts into staging under the backup root, creates an R safety snapshot of the current three folders, replaces them, verifies tree hashes, then deletes the used archive. R snapshots remain for undo.

## P — installed plugins, grouping, links and reports

- One row per CurseForge project. Different local folders/modules with the same `X-Curse-Project-ID` are merged. Modules without an ID inherit it through `RequiredDeps` / `Dependencies`. All local folders in the group are listed; unidentifiable add-ons remain separate.
- Type prefers `Category-zhCN`, `Category`, group metadata, then load/dependency hints. Description prefers `Notes-zhCN`, `Notes`, `Description`. TOC colour codes are removed; a missing description is stated explicitly. The table truncates long descriptions visually and shows the full text on hover; reports contain the full text.
- **CurseForge:** project link from a numeric/slug project ID or a CurseForge website field; otherwise an official name-search link is clearly marked.
- **Newbie Box:** official on-site search link with the plugin name, using the public `kw` parameter.
- **Black Box Workshop:** official homepage; its add-on library is a desktop-client feature with no reliable public per-add-on URL derivable from local TOC data. Search the displayed project name in the client.
- **NetEase DD:** official WoW plugin library entry; search the displayed project name in the page/client library.
- TOC files do not contain IDs for these three Chinese platforms. The tool stays offline and does not fabricate direct detail pages: Newbie Box uses a real official search URL; Black Box and NetEase DD links are labeled official platform entries with a name-search hint.
- P has fuzzy search, filters, sticky headers, select all visible, clear and invert. Only checked projects are exported. Markdown/CSV/PDF columns include name, type, description, four platform links, project ID, all grouped folders, version, author, size, file count and link provenance.

## Shared features

- **Retention:** at startup each backup type `A/B/C/D/R/S` and full `F` keeps the newest five; older ones are removed oldest-first. Only the startup pass performs automatic retention.
- **Restore:** verifies type, existence and SHA-256/tree/link target after restoring. A fully verified restore deletes the used backup; partial restore keeps remaining items. Before overwriting existing paths, a new R safety snapshot is created.
- **Reports:** Markdown, CSV and PDF only. Backup & Restore exports event overviews, full archive rows, per-item category/labels/account/realm/character/plugin/root type/path/file count/bytes/SHA-256/link target and D/S write logs. Other pages export their current data. PDF embeds a Windows CJK font; when unavailable it states a font warning.
- **Theme and readability:** high-contrast dark theme is default; a toggle switches to a light theme. Actual egui normal and `strong` text colors are tested for contrast on background, panel and card surfaces, plus buttons, badges and links. Seven data tables use sticky `TableBuilder` headers; the outer horizontal scroller no longer hides the last row behind the status bar.
- **Search and filter:** every data page and Help has case-insensitive fuzzy subsequence search (multiple whitespace tokens are AND) plus page-specific filters and shown/total counts. Filtering never changes hidden selections. S select-visible/invert only affects visible targets; clear removes all.
- **Sticky headers and bottom clearance:** A/P/S/F/B/C/D headers remain pinned while rows scroll. Rows have sufficient height for wrapped text; table height reserves space for action rows above the status panel.
- **Backups and privacy:** snapshots and reports contain local account/character identifiers. They are sensitive; do not upload them. Everything runs locally and no telemetry is sent.

## Limits and safety

- Offline heuristics: the tool does not know live armory status, add-on enable state or real last-use time. A uses local roster/SavedInstances evidence; B is “unclaimed by installed add-ons”, not proof of deletion; C uses recent SavedVariables mtime; D writes whole files without parsing Lua tables; S only handles file-level personalization and standard `profileKeys`.
- D links make multiple accounts share a physical directory. Any account write affects all linked accounts. Only NTFS junction targets that are ordinary directories are handled; do not run with the game writing WTF at the same time.
- Only `_retail_` is processed. Windows portable build; no installer and no registry writes.
- Fonts inside the full backup cover the `Fonts` folder, not `Fonts.bak`.

## Build and tests

Requirements: Rust stable MSVC. Offline build uses the project-local Cargo cache as configured in the build notes in this repository.

```powershell
cd wow-wtf-tool
$env:CARGO_HOME = "$PWD\.cargo-home"
cargo test --offline -- --test-threads=1
cargo build --release --offline
```

The suite uses isolated temporary fixtures, never the real WTF. It covers A/B/C/D/F/S flows, restore and rollback, retention, reports, directory-junction aliases, the entire-character backup, progress callbacks, grouped installed-plugin metadata/platform links, contrast, sticky headers, fuzzy search and the per-page filter controls. Latest release: 15 tests plus the i18n coverage test.

Runtime localization is embedded in the EXE. `locales/*.json`, `src/i18n_data.rs` and `tools/localize.py` keep the translated UI resources reproducible for development.
