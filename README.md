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

## Your notes on disk

Dusk creates its library under your system’s Documents folder, falling back
to your home directory. A photography notebook like the one above might look
like this.

```text
Dusk/
├── .dusk.json
├── Field notes/
│   ├── 2026-12-28.md
│   ├── Contact sheets.md
│   ├── North pier.md
│   ├── The last ferry.md
│   └── Tide tables.md
└── Travel/
    └── West pier timetable.md
```

**Bring an existing library.** Set `DUSK_HOME` to the folder that contains
your project folders. Dusk reads the Markdown files directly inside each
project. The hidden `.dusk.json` file remembers your last project and open notes.

```sh
# macOS or Linux
DUSK_HOME="$HOME/Notes" cargo run --locked
```

```powershell
# Windows PowerShell
$env:DUSK_HOME = "$HOME\Notes"
cargo run --locked
```

**Edit with other tools.** Dusk saves atomically after a pause in typing, on
navigation, and when the window loses focus or closes. Reload to pick up
external changes. If the file changed on disk while you were writing, choose
**Save a copy** to keep your draft alongside the external version.

**Link within a project.** Use `[[North pier]]`, give the link a different
label with `[[North pier|the pier]]`, or write a standard Markdown link such
as `[the pier](North%20pier.md)`.

### What goes online?

Writing, reading local files, and searching work offline. Two features can
make network requests.

- **Remote images.** Opening a note with an HTTP or HTTPS image requests it
  from its host. For offline images, use relative paths inside the project.
- **Optional summaries.** Install [Oh My Pi](https://github.com/can1357/oh-my-pi)
  and put `omp` on your `PATH`. When you choose **Summary**, Dusk passes the
  current note’s title and text to `omp`. Your configured model may process
  them remotely.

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
