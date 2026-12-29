# Dusk

A local-first Markdown notebook built in Rust with [Longbridge Native Shell](https://github.com/longbridge/nsh).

Dusk keeps each project in a folder and each note in a plain `.md` file. The reader and editor share a centered column. Hide the sidebar for a quiet writing space, or open it as a drawer in a narrow window.

## Getting started

Use the Rust toolchain pinned in [rust-toolchain.toml](rust-toolchain.toml). With rustup installed, Cargo selects it automatically.

| Platform | Build requirements |
| --- | --- |
| macOS | Xcode Command Line Tools |
| Windows | Visual Studio Build Tools with MSVC and the Windows SDK |
| Linux | C toolchain, pkg-config, GTK 4.14 or newer, and OpenSSL development headers |

```sh
cargo run --locked
```

On first launch, Dusk creates a Personal project with three example notes. To try Dusk in a separate folder, set `DUSK_HOME` to a directory of your choice before starting the app.

## Working with notes

- Search titles and body text across projects. Type a new title to create a note in the active project.
- Switch between rendered Markdown and the source editor. Select text and use the toolbar for bold, italics, strikethrough and inline code. In the reader you can check off tasks and copy code blocks.
- Connect notes with `[[Note Title]]`, `[[Note Title|Custom Label]]` or `[label](Note.md)`. Backlinks appear below each note. In Graph, drag to pan, scroll or pinch to zoom and select a node to follow a link.
- Open **Today** to start a daily note. In **Calendar**, pick a date to read or create its entry.
- Choose **Summary** on desktop to send the current note to the optional [omp CLI](https://github.com/oh-my-pi/oh-my-pi) through standard input. This uses your configured model, which may process the note remotely. Install `omp` on your `PATH` to enable summaries.

## Shortcuts

On macOS, use `⌘` in place of `Ctrl` for in-app shortcuts. The global shortcut stays `Ctrl Alt Space` on all desktops.

| Shortcut | Action |
| --- | --- |
| `Ctrl Alt Space` | Toggle Quick Search while Dusk is running |
| `Ctrl K` | Toggle search across projects |
| `Ctrl N` | Create a note in the current project |
| `Ctrl D` | Open or create today’s note |
| `Ctrl E` | Switch between Read and Edit |
| `Ctrl L` | Insert a wiki link while editing |
| `Ctrl S` | Save immediately |
| `Ctrl R` | Reload projects from disk |
| `Ctrl B` | Show or hide the sidebar |
| `Alt Left` / `Alt Right` | Go back or forward |
| `Left` / `Right` | Navigate months in Calendar |
| `↑` / `↓` | Move through search results |
| `Enter` / `Shift Enter` | Confirm the selection or open the selected note in Edit |
| `Esc` | Dismiss a panel or return to Read |

## Storage

The default desktop library is `Dusk` in the system Documents folder, falling back to the home directory. `DUSK_HOME` overrides the library path.

```text
Dusk/
├── .dusk.json
├── Personal/
│   ├── Writing in Dusk.md
│   ├── Markdown examples.md
│   └── Keyboard shortcuts.md
└── Research/
    └── Field notes.md
```

The `.dusk.json` file remembers your active project and last note in each project. Dusk saves atomically after a short pause, when you navigate away and when the window loses focus or closes. If the file changed on disk, **Save a copy** preserves your draft in a separate timestamped note.

Local image paths resolve inside the project folder. Opening a note containing a remote image requests that image over HTTP or HTTPS.

## Development

[The shared Rust component](src/lib.rs) is the root named in [nsh.json](nsh.json). [The desktop launcher](src/main.rs) starts the appropriate Native Shell backend. See [Native Shell’s Rust guide](https://nsh.dev/docs/rust/) for how platform runners mount the root.

The shared workspace handles safe areas, the software keyboard, touch navigation and app backgrounding. The test suite exercises phone layouts with NSH’s headless iOS and Android environments. Mobile builds and on-device testing are still pending.

```sh
cargo build --release --locked
cargo test --locked
cargo clippy --locked --all-targets -- -D warnings
cargo fmt --check
```
