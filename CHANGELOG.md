# Changelog

Every release has a section here; its text becomes the release notes on GitHub
(see [RELEASING.md](RELEASING.md)). Newest first.

## 0.2.3 - 2026-12-02

### Added
- **Show Git Changes**: right-click a folder in a git repository and pick *Show Git Changes...*, or use
  *Git: Show Changes* in the command palette. A popup lists what changed since the last commit as a
  tree that folds, like VS Code's source control view: edited, new and **deleted** files (a deleted
  file's name is struck through), staged changes in a group of their own, every file of a new folder,
  and single-child folders on one line (`public / assets / images`). Click a file to open it, or use
  the keyboard: `↑` `↓` move, `Enter` opens or folds, `←` `→` fold and unfold, `Esc` closes. On a
  folder of sites such as `/var/www` it has a header for each site that has changes. It follows a
  `git add` or `git commit` made in a terminal while it is open.

### Changed
- **The sidebar shows the files `.gitignore` skips**, dimmed. Until now `.env` files, logs, `vendor/`
  and build folders were not listed at all. *Ctrl+P* and *Find in Files* still leave them out.
  A folder opened inside an ignored one is not watched for changes (a build rewrites those all the
  time); it is read again each time it is opened.
- **Text files up to 256 MiB open as text** (it was 16 MiB), so a database dump of a couple of hundred
  megabytes is an ordinary tab. From 16 MiB on, a note in the status bar says that colors and git marks
  are off. While such a text is being edited, its unsaved draft is written at most every 20 seconds
  (and always when the editor closes). Files over 256 MiB still open in the hex view.

## 0.2.2 - 2026-11-30

### Added
- **Save As**: *File → Save As...*, `Ctrl+Shift+S` or *File: Save As...* in the command palette. The
  dialog opens in the file's folder with its current name; the text is written under the name you
  pick, the tab follows it (its title, and the highlighting by the new extension) and the old file
  keeps what it had. Picking the file's own name is an ordinary save, and a name that is open in
  another tab is refused. It is not offered in the hex and image views.
- **A first look at macOS.** The code now builds and its tests pass on macOS, checked on every change.
  There is no macOS download and no support yet: nobody has run VeloEdit on a Mac. A few details
  that only matter there are in: folders and links open with `open`, the editor font is Menlo, and
  changes made outside the editor are noticed in folders reached through a symlink such as `/tmp`.

## 0.2.1 - 2026-11-24

### Added
- **Git colors in the sidebar**, like in VS Code: in a git folder, a file that differs from the last
  commit is colored and gets a letter at the right edge: yellow **M** (edited), green **U** (new) or
  **A** (added to the index), red **!** (merge conflict). A folder shows a dot and the color of the
  strongest change inside it, so a change in a closed folder is still visible.
- A folder that holds several sites (such as `/var/www`) works too: every direct subfolder that has a
  `.git` is its own repository, and its row shows the strongest change in it.
- The colors follow your work: saving a file, opening a closed folder, and a `git commit`, `git add`
  or `git checkout` made in a terminal. *Git: Refresh Gutter* in the command palette refreshes them
  by hand. Without git, or outside a repository, nothing is colored.

### Fixed
- After a commit, checkout or `git add` made outside the editor, the git marks next to the line
  numbers of the open files kept comparing with the old commit until *Git: Refresh Gutter* was used.
  They now follow the new `HEAD` by themselves.

## 0.2.0 - 2026-11-22

### Added
- **View → Syntax…** (also: click the language in the status bar, or *View: Select Syntax...* in the
  command palette) lists every language and applies the one you pick to the current tab. *Auto Detect*
  gives the decision back to the file name and content.
- A text in a new, unsaved tab that starts like a web page is colored right away: `<!DOCTYPE html>`,
  `<html>`, `<head>`, `<body>` (also after `<!-- saved from url=... -->` comments), other `<!DOCTYPE`s
  and `<svg` as XML, plus the `<?xml`, `<?php` and `#!` lines that were already recognized.
- **View → Convert Indentation to Spaces / Tabs** (uses the tab size of the settings) and
  **View → Line Endings: Unix (LF) / Windows (CRLF)**, also in the command palette. Each is one undo
  step (undoing a line-ending change also brings back the old style for new lines).

### Fixed
- A file with an unknown name whose text had a multi-byte character (such as `ş` or `日`) at the 64th
  byte could crash the editor when its language was guessed from its first bytes.

## 0.1.2 - 2026-11-21

### Fixed
- In a split tab, a pane's name bar with a long file name (or a long first line, for an unsaved
  text) no longer pushes its **×** and its unsaved-changes dot out of sight and out of reach: the
  name is cut instead, also in a very narrow pane.

## 0.1.1 - 2026-11-14

### Added
- **Windows 10/11 x64 build (preview).** `veloedit-<version>-x86_64-windows.zip`: unpack it anywhere and
  run `veloedit.exe`. It is much less tested than the Linux build and not code-signed (SmartScreen
  asks for confirmation). The single-window handshake uses a named pipe, the editor font is Consolas,
  and the git change marks need Git for Windows.
- **Linux packages:** `.deb` (amd64, arm64), `.rpm` (x86_64, aarch64) and `.AppImage` (x86_64, aarch64)
  next to the tarballs. The `.rpm` is unsigned: install it with `dnf install ./veloedit-*.rpm`.

### Changed
- Saving retries the final rename a few times on Windows (a virus scanner may hold the new file for a moment).

## 0.1.0 - 2026-11-13

First public release.

### Editor
- Rope-based text editor with multi-cursor editing (`Ctrl+Click`, `Ctrl+D`, `Ctrl+Alt+↑/↓`),
  regex find and replace, soft wrap, bracket matching, minimap, git gutter and an undo history
  that never loses a step.
- Code folding for every language (indentation based), gutter arrows, *Fold All* / *Fold Level N*.
- Split view (right / down) with a name bar per pane, drag-and-drop tab reordering.
- Syntax highlighting for about 50 languages: 25 tree-sitter grammars plus a light lexer.
- Hex editor for binary files (in-place byte patching) and an image viewer.
- Markdown preview next to the source, with real wrapping tables.
- *Trim trailing whitespace on save* (off by default, keeps Markdown's two-space line breaks).

### Project
- Multi-root folder sidebar with file-type badges and a right-click menu (new, rename, trash,
  copy path); preview tabs (single click) and permanent tabs (double click).
- `Ctrl+P` fuzzy file open, `Ctrl+Shift+P` command palette, `Ctrl+Shift+F` find in files with
  `*.php, !vendor` style filters.

### Robustness
- Hot exit: tabs, folders and unsaved drafts come back after a restart; unsaved tabs are named
  after their first line.
- One window: opening a file from the file manager hands it to the running editor.
- Safe on network mounts (SFTP/sshfs/NFS over a flaky VPN): a mount that stops answering never
  freezes the window, reloads from disk are undoable and never empty a buffer, and a frozen
  window does not block the next launch.
- Starts in well under 100 ms; the UI thread never waits for disk, git or highlighting.

### Packaging
- Linux x86_64 and aarch64 tarballs with an installer that needs no root (`install.sh`).
  Built on Ubuntu 22.04: needs glibc 2.35 or newer.
