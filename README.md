<p align="center"><img src="brand/inlook.svg" width="112" height="112" alt="InLook icon"></p>

# InLook

A desktop mail client for macOS and Windows, built in Rust, that reads your mail from disk first.

Site: [pedramghdi.github.io/InLook](https://pedramghdi.github.io/InLook/)

Download: [0.1.0 for Mac and Windows](https://github.com/PedramGhdi/InLook/releases/tag/v0.1.0)

InLook keeps your mail in a local database and reads from it first, so opening a message never waits on the network.

## Built in Rust

Everything that touches your mail is Rust. Only the window is TypeScript.

| Layer | Crate | What it does |
|---|---|---|
| Engine | `inlook-engine` | Sign-in over IMAP with TLS (async-imap, native TLS), fetching the newest mail, passwords in the system keychain |
| Store | `inlook-store` | SQLite in WAL mode (rusqlite), FTS5 full-text search, keyset paging |
| Messages | `inlook-mime` | Parsing (mail-parser), HTML cleaning that drops scripts and tracking images (ammonia) |
| Bridge | `apps/desktop/src-tauri` | Tauri 2 commands with generated TypeScript types (tauri-specta), all work off the main thread |
| Window | `apps/desktop/src` | React in the system web view: WebKit on macOS, WebView2 on Windows |

It talks to any provider over IMAP and SMTP. There is no account to create and no server in between.

## Status

Early. Sign-in over IMAP (Gmail, Yahoo Mail, iCloud Mail, Fastmail or any IMAP server, with an app password), the local store, search and the main window work on macOS and Windows. Full message bodies, sending and live sync are next.

## Build

You need Rust (stable) and [Bun](https://bun.sh).

```sh
bun install
bun run dev        # run the app
bun run check      # format, lint and every test
bun --cwd apps/desktop run e2e   # end-to-end suite in the real window
```

The end-to-end suite can also sign in to a local IMAP server. With [GreenMail](https://greenmail-mail-test.github.io/greenmail/) running in Docker on ports 3143 and 3025:

```sh
INLOOK_E2E_IMAP=127.0.0.1:3143 INLOOK_E2E_SMTP=127.0.0.1:3025 bun --cwd apps/desktop run e2e
```

Try the window with 50,000 generated messages:

```sh
bun run bench:seed
INLOOK_DATA_DIR=target/bench-data bun run dev
```

## Keyboard

| Key | Action |
|---|---|
| `j` / `k` | Next / previous message |
| `/` | Search |
| `Esc` | Clear search |
| `⌘K` / `Ctrl+K` | Command palette |
| `⌘B` / `Ctrl+B` | Show or hide the sidebar |

## Benchmarks

`bench/` holds the corpus generator, the engine benchmark and a script that compares launch time, memory and idle CPU with other mail apps. Results land in `bench/results/` as CSV.

Latest run on an Apple M1 Pro with 16 GB, macOS 27.2 (29 November 2026). Medians of five launches:

| App | Size on disk | Launch to window | Memory at rest | CPU at rest |
|---|---|---|---|---|
| InLook, 50,000 generated messages, no account | 6.0 MB | 404 ms | 93 MB | 0.03% |
| Outlook for Mac, no account set up | 2.5 GB | 1,425 ms | 109 MB | 0.43% |

Windows 11, medians of five launches in a virtual machine:

| App | Size on disk | Launch to window | Memory at rest | CPU at rest |
|---|---|---|---|---|
| InLook, 50,000 generated messages, no account | 7.6 MB | 147 ms | 135 MB | 0.62% |
| New Outlook, no account set up | 79.9 MB | 16,079 ms | 188 MB | 5.16% |

Engine, same 50,000 messages: first page of 200 rows in 0.09 ms, search in 5 ms (median).

```sh
bun run bench:engine
bun run bench:apps     # macOS
powershell -File bench\windows\compare.ps1 -InLook <inlook-desktop.exe> -Data <seeded data dir>   # Windows
```

## Windows

The Windows build can be made on a Mac with [cargo-xwin](https://github.com/rust-cross/cargo-xwin) and LLVM:

```sh
rustup target add aarch64-pc-windows-msvc
bunx tauri build --runner cargo-xwin --target aarch64-pc-windows-msvc --no-bundle
```

`apps/desktop/e2e/run-windows.ps1` runs the end-to-end suite on Windows against that build.

## Layout

| Path | What lives there |
|---|---|
| `apps/desktop` | Tauri host (`src-tauri`) and the React interface (`src`) |
| `crates/inlook-engine` | Accounts, sync and the local action queue |
| `crates/inlook-store` | SQLite storage and full-text search |
| `crates/inlook-mime` | Message parsing and HTML cleaning |
| `bench` | Corpus, benchmarks and comparison scripts |

## License

GPL-3.0-or-later. See [LICENSE](LICENSE).
