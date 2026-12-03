# image-desk

A small web server for drawing still pictures in quick rounds, picking the good ones and
finishing them. It is one executable for Linux and Windows that serves its own page, keeps its
work in an SQLite database, and will drive a [ComfyUI](https://github.com/comfyanonymous/ComfyUI)
API for the pictures.

The server currently offers the models of its [catalog](#models), tells which of them the
ComfyUI it is set to has installed, and lets the page choose one of those. Drawing pictures is
not part of it yet.

On Windows, the [launcher](#launcher) comes with the server: a window that will install and
start ComfyUI and the server. It currently keeps the folder to install them into and the theme
of its window.

## Install

Download the archive for your system and its `.sha256` file from the
[Releases](https://github.com/miyabi-sunny-side/image-desk/releases) page.

| System | Archive | Executable inside |
| --- | --- | --- |
| Linux x86-64 | `image-desk-linux-x86_64.tar.gz` | `image-desk` |
| Windows x86-64 | `image-desk-windows-x86_64.zip` | `image-desk.exe`, `image-desk-launcher.exe` |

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

Then open <http://127.0.0.1:5020>. `GET /healthz` answers `ok`, `GET /api/info` answers the
version and the [switches](#environment) of the running server as JSON, and `GET /api/models`
answers the [models](#models) with whether each can be drawn with. Stop the server with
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

  | Setting | Default | Meaning |
  | --- | --- | --- |
  | `comfyui` | `http://127.0.0.1:8188` | The ComfyUI API the server draws with and asks for its model files. |
  | `catalogs` | none | More model catalogs, offered after the built-in one: file paths (relative to the folder of the settings file) or `http://` and `https://` addresses. |

  ```yaml
  comfyui: http://127.0.0.1:8188
  catalogs:
    - my-models.yaml
  ```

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

## Launcher

`image-desk-launcher.exe` opens a window, with no console window beside it, and needs no
settings. It shows the install folder, where ComfyUI, the models and the server are to be
placed. **変更…** opens the folder picker of Windows to choose another folder, for example on a
drive with more free space, and **既定に戻す** puts the default back. A folder is taken only if
the launcher can write in it. The theme of the window follows Windows (自動), or is light or dark
as chosen. The launcher does not install or start anything yet.

| | Windows | Linux |
| --- | --- | --- |
| Settings file | `%APPDATA%\image-desk\launcher.yaml` | `$XDG_CONFIG_HOME/image-desk/launcher.yaml` (default `~/.config/image-desk/launcher.yaml`) |
| Default install folder | `%LOCALAPPDATA%\image-desk` | `$XDG_DATA_HOME/image-desk` (default `~/.local/share/image-desk`) |

The launcher writes its settings file whenever a choice changes. A missing file means the
defaults. A file it cannot read is reported in the window, which opens with the defaults and
replaces the file on the next change.

## Models

The models the server offers come from catalogs. [`catalog.yaml`](catalog.yaml) is built into the
executable, and the `catalogs` setting adds more of the same form, read once at start. A catalog
that cannot be read or is not valid stops the start with its file or address named.

A catalog lists the files the models need under `files:`, each by its path inside the `models/`
folder of ComfyUI, with the address it is downloaded from, its SHA-256, its size and its role
(`model`, `text_encoder`, `vae`, `lora` or `taesd`). Each entry of `models:` names a family
(`sdxl`, `anima`, `krea2` or `moss-image`), the files it loads (`optional: true` for one it can do
without, `strength` for a LoRA), the recommended settings of a finished picture, and the share
of their steps a quick draft runs (gacha `cut`). The comments at the top of `catalog.yaml`
describe the form in full. Two catalogs that list the same model id, or different files at the
same path, stop the start.

A quick draft and the finished picture of the same seed are one picture: the draft runs the
first part of the very schedule of the finished picture and shows the model's estimate of the
finished picture at that point, decoded by the tiny autoencoder (`taesd`) of the family when
ComfyUI has it. A distilled model is drafted the same way, from a larger share of its few steps.
Both pictures are only shown by ComfyUI (`PreviewImage`), so they land among its temporary files
and not in its `output/` folder; the desk fetches them (`GET /view`).

A model can be chosen when ComfyUI lists every file it cannot do without. The server asks the
loader nodes of ComfyUI for the files of their folders (`GET /object_info/{node}`), so it
compares the names of the files, not their contents. Models whose files are missing stay in the
list but cannot be chosen, and the page lists the missing files. The built-in catalog carries no
model that its distributor presents as adult or uncensored.

The [`image-desk-catalog`](crates/catalog) crate reads and checks catalogs. It has no network or
file access, so other programs can share it.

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

The launcher is drawn with [GPUI](https://www.gpui.rs/) and needs no WebView. Build it with
`cargo build --locked --release -p image-desk-launcher`; the executable is
`target/release/image-desk-launcher.exe` on Windows. It also builds and runs on Linux, where it
needs the development files of libxcb, libxkbcommon and libxkbcommon-x11 to build, and an X11 or
Wayland session to run.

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

The tests of the launcher's window run in GPUI's test platform, with no display. To look at the
window as GPUI draws it, run the following on Linux. It lays the window out with the real text
system, draws it in the dark and light themes and at its smallest size with the real renderer
(Vulkan or OpenGL), and writes the pictures as PNG files into the folder given.

```sh
cargo run -p image-desk-launcher --example screenshot -- /tmp/launcher-pictures
```

## Releases

Pushing a tag `vX.Y.Z` that matches the version in `Cargo.toml` (`[workspace.package]`, shared by
the server and the launcher) runs [`.github/workflows/release.yml`](.github/workflows/release.yml).
It builds the server on Linux and on Windows and the launcher on Windows, checks that each
executable reports the tag's version, and publishes both archives with their `.sha256` files on
a GitHub Release.

## Repository layout

```text
.
├── .github/workflows/  # Release builds for Linux and Windows
├── bin/                # bin/verify, and the download of the browser for the page tests
├── client/             # The page: Svelte 5, Vite, jsdom tests and the npm lockfile
├── crates/catalog/     # The model catalog: its types, reading and checking
├── crates/launcher/    # The launcher: its GPUI window, settings and install folder
├── crates/paths/       # Where the server and the launcher keep their files on each system
├── src/                # The server: HTTP routes, command line, settings, database
├── tests/              # Integration tests against the real executable
├── Cargo.toml          # The server package and the Cargo workspace
├── catalog.yaml        # The built-in model catalog
└── DESIGN.md           # The design rules of the page and the launcher
```

The repository is a Cargo workspace whose root package is the server. Crates shared with other
programs join it under `crates/`.

## License

[MIT](LICENSE)
