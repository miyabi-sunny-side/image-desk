# image-desk

A small web server for drawing still pictures in quick rounds, picking the good ones and
finishing them. It is one executable for Linux and Windows that serves its own page, keeps its
work in an SQLite database, and will drive a [ComfyUI](https://github.com/comfyanonymous/ComfyUI)
API for the pictures.

The server currently opens its database, serves the page with its header and theme settings,
and answers a health check. Drawing pictures is not part of it yet.

## Install

Download the archive for your system and its `.sha256` file from the
[Releases](https://github.com/miyabi-sunny-side/image-desk/releases) page.

| System | Archive | Executable inside |
| --- | --- | --- |
| Linux x86-64 | `image-desk-linux-x86_64.tar.gz` | `image-desk` |
| Windows x86-64 | `image-desk-windows-x86_64.zip` | `image-desk.exe` |

On Linux, check the download and unpack it.

```sh
sha256sum -c image-desk-linux-x86_64.tar.gz.sha256
tar -xzf image-desk-linux-x86_64.tar.gz
```

On Windows (PowerShell), compare the printed hash with the one in the `.sha256` file, then
unpack the archive.

```powershell
Get-FileHash image-desk-windows-x86_64.zip -Algorithm SHA256
Expand-Archive image-desk-windows-x86_64.zip -DestinationPath image-desk
```

## Run

```sh
./image-desk
```

Then open <http://127.0.0.1:5020>. `GET /healthz` answers `ok`, and `GET /api/info` answers the
version and the [switches](#environment) of the running server as JSON. Stop the server with
<kbd>Ctrl</kbd>+<kbd>C</kbd>. The server listens on all IPv4 interfaces of the machine.

```text
usage: image-desk [--config FILE] [--state DIR]
       image-desk --version | --help
```

### Files

The server needs no settings to start. It reads its settings file and keeps its state in the
places of the user's system, unless the command line names others.

| | Linux | Windows | Option |
| --- | --- | --- | --- |
| Settings file | `$XDG_CONFIG_HOME/image-desk/config.yaml` (default `~/.config/image-desk/config.yaml`) | `%APPDATA%\image-desk\config.yaml` | `--config FILE` |
| State directory | `$XDG_STATE_HOME/image-desk` (default `~/.local/state/image-desk`) | `%LOCALAPPDATA%\image-desk` | `--state DIR` |

- The settings file is YAML. Every setting has a default, so a missing file at the default place,
  an empty file or one with only comments is valid. A file named with `--config` must exist.
  Settings the server does not know stop the start with the file and the setting named.
- The state directory holds the database `image-desk.sqlite3` (SQLite in WAL mode) and, in later
  versions, the pictures. It is made on the first start. A database written by a newer version
  of image-desk is refused instead of being changed.

### Environment

| Variable | Default | Meaning |
| --- | --- | --- |
| `PORT` | `5020` | HTTP port, a decimal number from 1 to 65535. Any other value stops the start. |
| `LOG_LEVEL` | `info` | `off`, `error`, `warn`, `info`, `debug` or `trace`. Other values mean `info`. |
| `IMAGE_DESK_VIDEO_DESK` | off | Whether finished pictures can be handed on to video-desk. |
| `IMAGE_DESK_RESTRICTED_CATEGORIES` | off | Whether the restricted category dictionary is offered. Set it explicitly where the server runs. |

The two switches take `on`, `true` or `1`, and `off`, `false` or `0`. Any other value, an empty
one included, stops the start with the variable named.

## Build from source

You need Rust 1.96.0 (the checked-in `rust-toolchain.toml` selects it through `rustup`) and
Node.js 24 with npm. The page is built first, because the executable embeds it.

```sh
npm --prefix client ci
npm --prefix client run build
cargo build --locked --release
```

The executable is `target/release/image-desk` (`image-desk.exe` on Windows). It needs no other
files at run time.

For development, run the server with `cargo run` and the page with hot reloading with
`npm --prefix client run dev`, then open <http://127.0.0.1:5173>. Vite passes `/api` on to the
server on port 5020.

## Verify changes

```sh
bin/verify          # every stage
bin/verify quick    # the stages that need neither the real executable nor a browser
bin/verify --force  # also the stages that passed on the same files before
```

`bin/verify` runs the formatters and linters of both languages, the type check of the page,
`designmd lint` on [`DESIGN.md`](DESIGN.md), the unit tests, the jsdom tests of the page
(`client/src/**/*.test.ts`), and the Rust integration tests. Stages that do not wait for each
other run side by side, and a stage is not run again on files it passed on. The logs of the
stages are in `target/verify/`. Run it before every commit: GitHub Actions does not run these
checks.

The integration tests start the real executable. [`tests/page.rs`](tests/page.rs) measures the
page in Chrome for Testing's headless shell, driven through its `chromedriver` over WebDriver,
one test after another. [`bin/browser`](bin/browser) downloads both programs of a pinned version,
checked against pinned SHA-256 sums, into `${XDG_CACHE_HOME:-~/.cache}/chrome-for-testing/` on
first use. The browser tests need Linux on x86-64 and Python 3.

## Releases

Pushing a tag `vX.Y.Z` that matches the version in `Cargo.toml` runs
[`.github/workflows/release.yml`](.github/workflows/release.yml). It builds the executable on
Linux and on Windows, checks that each one reports the tag's version, and publishes both
archives with their `.sha256` files on a GitHub Release.

## Repository layout

```text
.
├── .github/workflows/  # Release builds for Linux and Windows
├── bin/                # bin/verify, and the download of the browser for the page tests
├── client/             # The page: Svelte 5, Vite, jsdom tests and the npm lockfile
├── src/                # The server: HTTP routes, command line, places, settings, database
├── tests/              # Integration tests against the real executable
├── Cargo.toml          # The server package and the Cargo workspace
└── DESIGN.md           # The design rules of the page
```

The repository is a Cargo workspace whose root package is the server. Crates shared with other
programs join it under `crates/`.

## License

[MIT](LICENSE)
