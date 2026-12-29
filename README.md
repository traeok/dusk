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

**Try the starter notebook.** On first launch, Dusk creates a **Personal**
project with three example notes. Open **Writing in Dusk** and follow the
**Markdown examples** link. In **Edit**, select a phrase and use the toolbar
to format it. Switch to **Read** to check off a task or copy a code block.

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
Click a folder to collapse or expand it. To move an open note, use **Move note**
in the toolbar and choose a folder or **Project root**. This moves the Markdown
file. After a move or rename, check links and image paths in affected notes.
Dusk leaves the Markdown unchanged.

**Edit with other tools.** Dusk saves atomically after a pause in typing, on
navigation, and when the window loses focus or closes. Reload to pick up
external changes. If the file changed on disk while you were writing, choose
**Save a copy** to keep your draft alongside the external version.

**Link within a project.** A wiki link like `[[North pier|the pier]]` looks
in the note’s own folder first, then the project root, then for a unique
match elsewhere. Use a project-relative path such as
`[[Photography/The last ferry]]` to distinguish notes with the same title.
Markdown links and images are relative to the current note. From
`Photography/The last ferry.md`, write `[the pier](../North%20pier.md)`.

## Settings

Open the gear beside **Reload** at the bottom of the sidebar. Changes apply
immediately and are saved for this library.

- **Sidebar view** controls the height of note rows. Compact hides previews,
  Default shows a short preview and Roomy keeps the original spacing.
- **Theme** offers Dusk, Aurora, Ember and a light theme called Linen.
- **Date format** controls displayed dates and new daily filenames. The default
  is `YYYY-MM-DD`. Today and Calendar still find existing entries in any
  supported format, including entries moved to a subfolder.
- **Summaries** on desktop can use [Oh My Pi](https://github.com/can1357/oh-my-pi)
  (`omp`, the default), [Claude Code](https://code.claude.com/docs/en/cli-reference)
  (`claude`) or [Codex CLI](https://developers.openai.com/codex/cli/) (`codex`).
  Install and sign in to the CLI you want, then make sure it’s on your `PATH`.
  Choose **Model** to load and search the CLI’s available models. Use the
  refresh button to check again or choose **CLI default** to follow the CLI’s
  configuration. Dusk remembers your model choice separately for each CLI.

### What goes online?

Writing, reading local files, and searching work offline. Two features can
make network requests.

- **Remote images.** Opening a note with an HTTP or HTTPS image requests it
  from its host. For offline images, use relative paths inside the project.
- **Optional summaries.** Loading the model list may contact your provider.
  Dusk sends the current note’s title and text to the selected CLI only when
  you choose **Summary** or retry a summary. Your model may process them remotely.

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
in simulated iOS and Android environments. Mobile builds and device testing
are still pending.

```sh
cargo build --release --locked
cargo test --locked
cargo clippy --locked --all-targets -- -D warnings
cargo fmt --check
```
