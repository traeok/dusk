<p align="center">
  <img src="docs/banner.svg" width="100%" alt="Dusk">
</p>

<p align="center">
  <strong>A local-first Markdown notebook.</strong><br>
  Write offline, link your notes, and search from any app.
</p>

<p align="center">
  <a href="#getting-started">Get started</a> ·
  <a href="#your-notes-on-disk">Storage</a> ·
  <a href="#settings">Settings</a> ·
  <a href="#keyboard-shortcuts">Shortcuts</a>
</p>

![Dusk showing a photography note called The last ferry, with linked locations, a checklist and backlinks to a contact sheet and a daily entry](docs/reader.png)

Dusk keeps each project in a folder and each note in a plain `.md` file.
Open the same files in another editor or keep the whole notebook in Git.
You don’t need an account or an import step.

## Getting started

Build Dusk from source with [rustup](https://rustup.rs/) and the tools for
your platform. Rustup picks up the [pinned toolchain](rust-toolchain.toml)
automatically.

| Platform | Build requirements |
| --- | --- |
| macOS | Xcode Command Line Tools |
| Windows | Visual Studio Build Tools with MSVC and the Windows SDK |
| Linux | C toolchain, pkg-config, GTK 4.14 or newer, and OpenSSL development headers |

```sh
git clone https://github.com/traeok/dusk.git
cd dusk
cargo run --locked
```

On macOS, build and open the app bundle to see the Dusk icon in Finder.

```sh
sh scripts/bundle-macos.sh
open target/release/Dusk.app
```

**Try the starter notebook.** On first launch, Dusk creates a **Personal**
project with three example notes. Open **Writing in Dusk** and follow the
**Markdown examples** link. In **Edit**, select a phrase and use the toolbar
to format it. Switch to **Read** to check off a task or copy a code block.

Click the open note’s name in the breadcrumb to browse the current project.
Expand folders or type to filter files and folders by name or path. Use the
arrow keys and **Enter** to open a note, or **Shift Enter** to edit it.

### Run on an iPhone

On an Apple silicon Mac, open Xcode and finish its first-launch setup.
From the repository root, install the Rust targets and open the project.

```sh
rustup target add aarch64-apple-ios aarch64-apple-ios-sim
open ios/Dusk.xcodeproj
```

1. In Xcode, sign in under **Settings → Accounts**. Select the **Dusk**
   target, open **Signing & Capabilities** and choose your development team.
   If Xcode reports that `app.dusk.notes` is taken, set a unique bundle ID.
2. Connect and unlock your iPhone, trust the Mac if prompted and enable
   **Developer Mode** under **Settings → Privacy & Security** on the phone.
3. Select your iPhone as the run destination and press **⌘R**. For a local
   preview, select an iPhone simulator and press **⌘R**.

The iPhone app runs in portrait on iOS 15 or later. Its local library lives
in **Files → On My iPhone → Dusk → Dusk**. To bring over your Mac notes,
copy the project folders there and tap **Reload** in the sidebar.

## Right-click menus

Right-click a note or folder in the sidebar to work on it without opening
it first. You can rename a folder, create a subfolder, move or duplicate a
note, copy its wiki link or file path, or reveal it in your file manager.
**Move to Trash** asks for confirmation before sending a note to the system
trash. Right-click the project name or empty sidebar space for project actions.

In **Edit**, right-click a selection to toggle Markdown formatting or choose
**Turn Into** to convert whole lines to a heading, list, checklist or quote.
**Link to Note** keeps the selected words as the link label. **Extract to
New Note** saves the selection in a new file beside the original and replaces
it with a wiki link. Undo restores the text and keeps the new file.

In **Read**, right-click the text to copy the original Markdown, copy a link
to the note or switch to editing. On macOS, Control-click also opens these menus.

## Your notes on disk

Dusk creates its library under your system’s Documents folder, falling back
to your home directory. A photography notebook like the one above might look
like this.

```text
Dusk/
├── .dusk.json
├── Field notes/
│   ├── 2026-12-28.md
│   ├── Photography/
│   │   ├── Contact sheets.md
│   │   └── The last ferry.md
│   ├── North pier.md
│   └── Tide tables.md
└── Travel/
    └── West pier timetable.md
```

**Bring an existing library.** Set `DUSK_HOME` to the folder that contains
your project folders. Dusk reads Markdown throughout each project, skipping
hidden files, hidden folders and symbolic links. The hidden `.dusk.json`
file remembers your preferences, collapsed folders and open notes.

```sh
# macOS or Linux
DUSK_HOME="$HOME/Notes" cargo run --locked
```

```powershell
# Windows PowerShell
$env:DUSK_HOME = "$HOME\Notes"
cargo run --locked
```

**Organize notes.** Use the folder-plus button beside **Notes** to create
a folder. Each folder has its own buttons for adding subfolders and notes.
Click a folder to collapse or expand it. Drag a note onto a folder in the
sidebar to move it there. Drop it on the project name or **Notes** to move
it to the project root. To move an open note, use **Move note**
in the toolbar and choose a folder or **Project root**. This moves the Markdown
file. When a move or rename affects wiki or Markdown links, Dusk shows a
five-second countdown before updating them. Choose **Keep links as is** to
cancel the edits. Check image paths separately after moving a note.

**Edit with other tools.** Dusk saves atomically after a pause in typing, on
navigation, and when the window loses focus or closes. Dusk automatically
detects changes to Markdown files and folders throughout the active project.
Renaming or moving the open note within the project keeps it open at its new location.
Use **Reload** to refresh all projects manually. If the file changed on disk
while you were writing, choose
**Save a copy** to keep your draft alongside the external version.

**Link within a project.** A wiki link like `[[North pier|the pier]]` looks
in the note’s own folder first, then the project root, then for a unique
match elsewhere. Use a project-relative path such as
`[[Photography/The last ferry]]` to distinguish notes with the same title.
Markdown links and images are relative to the current note. From
`Photography/The last ferry.md`, write `[the pier](../North%20pier.md)`.

## Settings

Open the gear beside **Reload** at the bottom of the sidebar. Changes apply
immediately and are saved for this library. **Appearance** contains the theme
and sidebar options, **Dates** sets the date format, and **Summaries** on
desktop contains the provider, model and summary style controls.

- **Sidebar view** controls the height of note rows. Compact hides previews,
  Default shows a short preview and Roomy keeps the original spacing.
- **Auto-hide sidebar** on desktop reveals the sidebar when you move the
  pointer to the left edge of the window. It hides when you move away.
  Use the sidebar button or the usual sidebar shortcut to open it manually.
- **Theme** offers Dusk, Aurora, Ember, Ocean and Forest, plus three light
  themes, Linen, Rose and Frost.
- **Date format** controls displayed dates and new daily filenames. The default
  is `YYYY-MM-DD`. Today and Calendar still find existing entries in any
  supported format, including entries moved to a subfolder.
  **Rename existing notes** converts filenames in the previous format across
  all projects and subfolders. If a destination already exists, Dusk stops
  before renaming any files.
- **Summaries** are off by default. On desktop, use **Enable summaries** in
  Settings → Summaries to show the toolbar button and configuration options.
  Turning it off cancels a running summary and clears the result. Dusk keeps
  your choices for next time.
- Enabled summaries can use [Oh My Pi](https://github.com/can1357/oh-my-pi)
  (`omp`, the default), [Claude Code](https://code.claude.com/docs/en/cli-reference)
  (`claude`) or [Codex CLI](https://developers.openai.com/codex/cli/) (`codex`).
  Install and sign in to the CLI you want, then make sure it’s on your `PATH`.
  Choose **Model** to load and search the CLI’s available models. Use the
  refresh button to check again or choose **CLI default** to follow the CLI’s
  configuration. Dusk remembers the model and **Thinking level** separately
  for each CLI. Available levels depend on the model.
- **Tone** and **Perspective** apply to summaries from all providers.
  **Concise** and **Infer from note** preserve the original instructions.
  Select **First-person** or **Third-person** to request a specific perspective.

### What goes online?

Writing, reading local files, and searching work offline. Two features can
make network requests.

- **Remote images.** Opening a note with an HTTP or HTTPS image requests it
  from its host. For offline images, use relative paths inside the project.
- **Optional summaries.** Loading the model list may contact your provider.
  **Preview contents before summarizing** and **Redact sensitive data** are
  independent switches, both on by default in Settings → Summaries.
  With preview on, **Summarize** and **Retry** let you review and edit the
  text before confirming. **Reset** restores the original preview. Edits
  apply only to that request. With preview off,
  both actions send immediately. Redaction masks IP addresses and common
  credentials locally and leaves domain names visible. Your model may process
  the submitted text remotely.

## Keyboard shortcuts

On macOS, use <kbd>⌘</kbd> in place of <kbd>Ctrl</kbd> for in-app shortcuts.
Global Quick Search uses <kbd>Ctrl</kbd> + <kbd>Alt</kbd> + <kbd>Space</kbd>
on all desktops.

| Shortcut | Action |
| --- | --- |
| `Ctrl K` | Search all projects or type a new title to create a note |
| `Ctrl N` | Create a note in the current project |
| `Ctrl D` | Open or create today’s daily note |
| `Ctrl E` | Switch between Read and Edit |
| `Ctrl L` | Insert a wiki link while editing |
| `Ctrl B` | Show or hide the sidebar |
| `Ctrl ,` | Open Settings |
| `Ctrl S` | Save immediately |
| `Ctrl Shift S` | Summarize the current note when summaries are enabled |
| `Ctrl Enter` | Confirm and send the summary preview. Enter alone inserts a newline |
| `Ctrl R` | Reload projects from disk |
| `Alt ←` / `Alt →` | Go back or forward |
| `←` / `→` | Change months in Calendar |
| `↑` / `↓` | Move through search results |
| `Enter` / `Shift Enter` | Confirm a selection or open a search result in Edit |
| `Esc` | Dismiss a panel or return to Read |

## Development

Dusk is written in Rust with [Longbridge Native Shell](https://github.com/longbridge/nsh).
The [desktop launcher](src/main.rs) starts the platform backend. The
[shared UI](src/lib.rs) is the root declared in [nsh.json](nsh.json).
See the [Native Shell Rust guide](https://nsh.dev/docs/rust/) for details
on platform runners.

The screenshot shows the macOS app with a sample library. The
[headless tests](src/app/spotlight_tests.rs) also exercise the compact layout
in simulated iOS and Android environments. The [iOS project](ios/Dusk.xcodeproj)
builds the shared Rust app for iPhone and the iOS Simulator.

```sh
cargo build --release --locked
cargo test --locked
cargo clippy --locked --all-targets -- -D warnings
cargo fmt --check
```
