![UniLang banner: a glowing orb orbited by conversion target files](assets/unilang-banner.jpg)

# 🌐 UniLang

UniLang (Universal + Language) is a unified language whose single source
file (`.uni`) can be executed directly and converted to major programming
languages and data formats. It ships as one static binary built with the Go
standard library only — no Python, Node.js, or other runtime is required to
run UniLang itself. The same scope is also available as a Rust standalone
binary under `rust/` (see [Install](#install)); both binaries accept the
same commands and produce the same output.

[日本語 README](README.md) (the Japanese README is canonical)

[![CI](https://github.com/unilang-dev/unilang/actions/workflows/ci.yml/badge.svg)](https://github.com/unilang-dev/unilang/actions/workflows/ci.yml)
[![Release](https://img.shields.io/github/v/release/unilang-dev/unilang)](https://github.com/unilang-dev/unilang/releases)
[![License: MIT](https://img.shields.io/badge/license-MIT-blue.svg)](LICENSE)

The current published release is **v0.2.2**. See
[CHANGELOG.md](CHANGELOG.md) (Japanese, canonical) for changes.

## Features

| Area | Details |
| --- | --- |
| Language generation (13) | Python, JavaScript, TypeScript, Go, Ruby, PHP, Rust, Java, C#, Kotlin, Swift, C, C++ |
| Format conversion (7) | JSON, YAML, TOML, XML, CSV, Markdown, HTML |
| Reverse conversion | JSON / CSV / YAML / TOML → UniLang, and subsets of all 13 languages → UniLang (including generated code round-trips) |
| Language core | variables, arithmetic, string concatenation, comparison and logic, `if`/`else`, `while`, `for-in`, functions (recursion included), lists, dictionaries, built-ins (`print`, `len`, `range`, `str`, `int`, `push`) |
| Advanced constructs | classes with inheritance (multiple inheritance, static members, `private` methods/fields), exceptions (`try`/`catch`/`finally`/`throw`), `switch`/`match`/`when`, let-bound lambdas (`let f = lambda(x) x + 1`), `struct` (class alias), generics (static + runtime checks), type annotations/inference, `async fn`/`await` (deterministic sequential semantics, all 13 targets) |
| Single binary | Available in Go (stdlib only, static link) and Rust (`regex` crate only for reverse conversion) |

### Go vs Rust editions

| Item | Go edition (default) | Rust edition |
| --- | --- | --- |
| External dependencies | None (standard library only) | `regex` crate only (reverse conversion) |
| Commands & output | `run` / `convert` / `targets` / `self-update` / `--version` | Identical to Go |
| Release asset naming | `unilang-<os>-<arch>` | `unilang-rust-<os>-<arch>` |
| Self-update transport | Go stdlib `net/http` + `crypto/sha256` | `curl` (PowerShell fallback on Windows) + built-in SHA-256 |

## Install

### Installation methods

| Method | OS | Status | Notes |
| --- | --- | --- | --- |
| One-line installer (`install.sh`) | Linux / macOS | Available (`main`) | Downloads, verifies `SHA256SUMS`, installs, and updates `PATH`; supports Go/Rust |
| One-line installer (`install.ps1`) | Windows | Available (`main`) | Downloads, verifies `SHA256SUMS`, installs, and updates user `PATH`; supports Go/Rust |
| Homebrew Tap | macOS / Linux | Planned (not published yet) | Formula templates live under `packaging/homebrew/` |
| Scoop Bucket | Windows | Planned (not published yet) | Manifest templates live under `packaging/scoop/` |
| Manual download | All listed platforms | Available ([Releases](https://github.com/unilang-dev/unilang/releases)) | Download binary directly, verify `SHA256SUMS`, place on `PATH` |
| Build from source | Go / Rust toolchain | Available | Build locally for any OS/architecture |

### One-line installers

#### Linux / macOS (`install.sh`)

```sh
# Install latest Go edition (default)
curl -fsSL https://raw.githubusercontent.com/unilang-dev/unilang/main/install.sh | sh

# Install Rust edition
curl -fsSL https://raw.githubusercontent.com/unilang-dev/unilang/main/install.sh | sh -s -- --edition rust

# Pin version and install directory (add --no-path to skip shell rc edits)
curl -fsSL https://raw.githubusercontent.com/unilang-dev/unilang/main/install.sh | sh -s -- --version v0.2.2 --install-dir "$HOME/.local/bin"
```

#### Windows PowerShell (`install.ps1`)

```powershell
# Install latest Go edition (default)
irm https://raw.githubusercontent.com/unilang-dev/unilang/main/install.ps1 | iex

# Install Rust edition
$env:UNILANG_EDITION = "rust"
irm https://raw.githubusercontent.com/unilang-dev/unilang/main/install.ps1 | iex

# Pass parameters explicitly
& ([scriptblock]::Create((irm https://raw.githubusercontent.com/unilang-dev/unilang/main/install.ps1))) -Edition go -Version v0.2.2
```

### Prebuilt release assets

| OS / Architecture | Go asset | Rust asset | Notes |
| --- | --- | --- | --- |
| Linux amd64 | `unilang-linux-amd64` | `unilang-rust-linux-amd64` | Supported by `install.sh` |
| Linux arm64 | `unilang-linux-arm64` | `unilang-rust-linux-arm64` | Supported by `install.sh` |
| macOS arm64 | `unilang-darwin-arm64` | `unilang-rust-darwin-arm64` | Supported by `install.sh` (build from source on Intel Mac) |
| Windows amd64 | `unilang-windows-amd64.exe` | `unilang-rust-windows-amd64.exe` | Supported by `install.ps1` |

For manual installation, download the matching binary and `SHA256SUMS` from
[Releases](https://github.com/unilang-dev/unilang/releases), verify the checksum,
and place the binary on your `PATH`.

### Package managers (templates ready, not published yet)

The external repositories `i-mabu/homebrew-tap` and `i-mabu/scoop-bucket`
are **not created or published yet**. Ready-to-use Formula/Manifest templates
and a generator script live under [`packaging/`](packaging/README.md) (Japanese),
and `.github/workflows/release.yml` regenerates them from `SHA256SUMS` on
each tagged release.

Planned commands once those repositories are published:

| Package manager | Go edition | Rust edition |
| --- | --- | --- |
| Homebrew (macOS / Linux) | `brew install i-mabu/tap/unilang` | `brew install i-mabu/tap/unilang-rust` |
| Scoop (Windows) | `scoop bucket add unilang https://github.com/i-mabu/scoop-bucket && scoop install unilang` | `scoop install unilang-rust` |

### Build from source

| Edition | Requirements | Command | Output |
| --- | --- | --- | --- |
| Go | Go 1.26+ (1.27.x recommended), no external deps | `CGO_ENABLED=0 go build -o unilang .` | `./unilang` |
| Rust | stable Rust, `regex` crate only | `cd rust && cargo build --release` | `rust/target/release/unilang` (`.exe` on Windows) |

## Updating

Use `self-update` to check for and apply updates manually. Normal commands
never overwrite the binary automatically.

| Command | Behavior |
| --- | --- |
| `unilang self-update --check` | Check latest release and print status only (no download or replacement) |
| `unilang self-update` | Download latest release, verify `SHA256SUMS`, and replace the binary atomically |
| `unilang self-update --edition rust` | Update using the Rust edition asset (defaults to the running binary's edition) |

Updates are staged in the same directory and verified before replacement.
On Windows, the running `unilang.exe` is renamed aside to `.old` before
moving the new binary into place.

After a successful normal command (`run` / `convert` / `targets`), if `stderr`
is an interactive terminal and neither `CI` nor `UNILANG_NO_UPDATE_CHECK` is
set, UniLang checks for a newer release with a 24-hour local cache and prints
a single-line notice to `stderr` only (never `stdout`).

### Installer and updater environment variables

| Variable | Applies to | Description |
| --- | --- | --- |
| `UNILANG_EDITION` | Installers | `go` (default) or `rust` |
| `UNILANG_VERSION` | Installers | Version tag to install (e.g. `v0.2.2`, default: `latest`) |
| `UNILANG_INSTALL_DIR` | Installers | Target directory (Linux/macOS default: `~/.local/bin`, Windows default: `%LOCALAPPDATA%\Programs\UniLang\bin`) |
| `UNILANG_NO_PATH` | Installers | Set to `1` to skip modifying `PATH` |
| `UNILANG_NO_UPDATE_CHECK` | CLI | Set to `1` or `true` to disable passive update notices |

## Usage

| Command | Purpose |
| --- | --- |
| `unilang --version` | Print version |
| `unilang run <file.uni>` | Run a UniLang source file |
| `unilang convert --to <target> <file.uni>` | Convert to one of 13 languages or 7 formats |
| `unilang convert --from <format> <file>` | Reverse-convert from json/csv/yaml/toml or any of the 13 languages |
| `unilang convert ... -o <file>` | Write output to a file instead of stdout |
| `unilang targets` | List supported languages, formats, and reverse conversions |
| `unilang self-update [--check]` | Check for or apply updates manually |

```sh
unilang --version
unilang run examples/hello.uni
unilang convert --to python examples/hello.uni
unilang convert --to json examples/data.uni
unilang convert --from json examples/data.json
unilang convert --from python examples/hello.py
unilang targets
unilang self-update --check
```

## Example

```uni
let name = "UniLang"
let scores = [80, 90, 100]
fn total(xs) {
  let sum = 0
  for x in xs {
    sum = sum + x
  }
  return sum
}
print("Hello, " + name)
print(total(scores))
```

Running this file and running the generated Python, JavaScript, and Go
versions all produce the same output. See `examples/` for the sample
source and every conversion result.

## Limitations

| Area | Constraint / behavior |
| --- | --- |
| Reverse conversion | Covers subsets of all 13 languages; unsupported constructs (imports/`require`, goroutine/channel, thread spawning) stop with an explicit error. Python comprehensions, JS template literals, and `map`/`filter` assignment forms are expanded to loops/concatenation where meaning is preserved. |
| Async | Supported on all 13 targets (`async fn init` is an explicit error on the nine lowering targets and on static/private/multiple-inheritance classes). |
| Generics, lambdas & control flow | Generics have both static and runtime type checks. Inline lambdas are general values with closure semantics on all 13 targets. `break` inside a switch arm exits an enclosing loop, and `finally` runs across `return`/`break`/`continue`/throw. |
| Classes | Static/private/multiple-inheritance classes and declared fields (`let`/`private let`) generate for all 13 targets. Native-class targets (Python/JS/TS/Ruby/PHP) flatten inheritance; Rust static fields use `thread_local!` and Swift uses globals. |
| Runtime & verification | Rust, Java, C#, Kotlin, Swift, C, and C++ output includes a small generic value runtime. All 13 language outputs are verified by execution for hello/class/inheritance samples (Kotlin, Swift, Rust, and C# verified with official toolchains on 2026-12-31, including static/private/multiple-inheritance/declared fields for Kotlin, Swift, and C#). |
| Reserved words | Identifiers colliding with a target language's reserved words (e.g. `base` in C#, `object` in Kotlin) are renamed with a `_uni` suffix in that target's output only. |

See [docs/design.md](docs/design.md) for the design and the staged plan
(Japanese, canonical).

## Development

```sh
gofmt -l *.go
go vet .
go test . -count=1
CGO_ENABLED=0 go build -o unilang .
cd rust && cargo test --release --locked
```

| Target | CI checks |
| --- | --- |
| Go (1.26 / 1.27) | `gofmt -l *.go`, `go vet .`, `go test . -count=1`, 4-platform cross-builds (1.27 only) |
| Rust (stable) | `RUSTFLAGS="-D warnings" cargo test --release --locked` |
| Windows / macOS (Go 1.27 / Rust stable) | Go/Rust tests and self-update mocks; `install.ps1` parser and bad-checksum mock; `install.sh` install and bad-checksum mocks; Homebrew Ruby syntax; Scoop JSON |
| Installers & packaging (Linux) | `sh -n install.sh`, `sh -n packaging/update-manifests.sh`, Scoop JSON syntax validation |

See [CONTRIBUTING.md](CONTRIBUTING.md) and [SECURITY.md](SECURITY.md)
(Japanese, canonical).

## Repository layout

| Path | Role |
| --- | --- |
| `*.go` (root) | Lexer, parser, interpreter, target generators, reverse/format conversion, self-update (`update.go`), and tests (`unilang_test.go`, `update_test.go`) |
| `rust/` | Rust standalone binary covering the same scope (only dependency: `regex`) |
| `install.sh` / `install.ps1` | One-line installers (Linux/macOS and Windows PowerShell) |
| `packaging/` | Homebrew Formula / Scoop Manifest templates and generator script ([details](packaging/README.md)) |
| `examples/` | Sample sources (`.uni`) and every conversion result |
| `docs/design.md` | Design document and staged plan (Japanese, canonical) |
| `README.md` / `README.en.md` | Japanese README (canonical) / English README |
| `CHANGELOG.md` | Changelog (Japanese, canonical; Keep a Changelog format) |
| `CONTRIBUTING.md` / `SECURITY.md` | Contribution and vulnerability reporting guides (Japanese, canonical) |
| `.github/` | CI (`ci.yml`), tag-triggered releases (`release.yml`), and Dependabot (`dependabot.yml`) |

## License

[MIT](LICENSE)
