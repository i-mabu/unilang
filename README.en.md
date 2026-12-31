![UniLang banner: a glowing orb orbited by conversion target files](assets/unilang-banner.jpg)

# 🌐 UniLang

UniLang (Universal + Language) is a unified language whose single source
file (`.uni`) can be executed directly and converted to major programming
languages and data formats. It ships as one static binary built with the Go
standard library only — no Python, Node.js, or other runtime is required to
run UniLang itself.

[日本語 README](README.md) (the Japanese README is canonical)

[![CI](https://github.com/i-mabu/unilang/actions/workflows/ci.yml/badge.svg)](https://github.com/i-mabu/unilang/actions/workflows/ci.yml)
[![Release](https://img.shields.io/github/v/release/i-mabu/unilang)](https://github.com/i-mabu/unilang/releases)
[![License: MIT](https://img.shields.io/badge/license-MIT-blue.svg)](LICENSE)

The current published release is **v0.1.0**. Unreleased changes on `main`
(13 language targets, classes/inheritance, exceptions, generics, async,
and wider reverse conversion) are proposed as **v0.2.0**; see the
[Unreleased] section of [CHANGELOG.md](CHANGELOG.md) (Japanese, canonical)
and the [draft release notes](docs/release-notes-v0.2.0-draft.md).

## Features

- **Language generation (13)**: Python, JavaScript, TypeScript, Go, Ruby,
  PHP, Rust, Java, C#, Kotlin, Swift, C, C++
- **Format conversion (7)**: JSON, YAML, TOML, XML, CSV, Markdown, HTML
- **Reverse conversion**: JSON → UniLang, CSV → UniLang, YAML → UniLang,
  TOML → UniLang, and Python / JavaScript / Go subsets → UniLang
- **Language core**: variables, arithmetic, string concatenation,
  comparison and logic, `if`/`else`, `while`, `for-in`, functions
  (recursion included), lists, dictionaries, and built-ins
  (`print`, `len`, `range`, `str`, `int`, `push`), classes with single
  inheritance (`class` / `extends` / `super`), exceptions
  (`try` / `catch` / `throw`), generics syntax with runtime erasure
  (`fn f<T>(...)`), and async (`async fn` / `await`, deterministic
  sequential semantics)
- **Single binary**: statically linked, standard library only,
  cross-built for Linux / Windows / macOS

## Install

Download the binary for your platform from the
[Releases](https://github.com/i-mabu/unilang/releases) page and place it on
your `PATH`. Verify the download against `SHA256SUMS` if you like.

Or build from source (Go 1.26+, latest stable 1.27.x recommended; no external dependencies):

```sh
CGO_ENABLED=0 go build -o unilang .
```

## Usage

```sh
unilang --version
unilang run examples/hello.uni
unilang convert --to python examples/hello.uni
unilang convert --to json examples/data.uni
unilang convert --from json examples/data.json
unilang convert --from python examples/hello.py
unilang targets
```

Use `-o <file>` with `convert` to write the result to a file instead of
standard output.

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

- Reverse conversion covers Python / JavaScript / Go subsets only;
  unsupported constructs stop with an explicit error.
- Async generation supports Python, JavaScript, TypeScript, and Go;
  other targets stop with an explicit error. Generics are erased at
  runtime (no type checking).
- Rust, Java, C#, Kotlin, Swift, C, and C++ output includes a small
  generic value runtime. All 13 language outputs are verified by
  execution for the hello/class/inheritance samples (Kotlin, Swift,
  Rust, and C# verified with official toolchains on 2026-12-31).

See [docs/design.md](docs/design.md) for the design and the staged plan
(Japanese, canonical).

## Development

```sh
gofmt -l *.go
go vet .
go test . -count=1
CGO_ENABLED=0 go build -o unilang .
```

CI runs these checks on Go 1.26 and 1.27, plus cross-builds for Linux
(amd64/arm64), Windows (amd64), and macOS (arm64). See
[CONTRIBUTING.md](CONTRIBUTING.md) and [SECURITY.md](SECURITY.md)
(Japanese, canonical).

## Repository layout

- `*.go` (root): lexer, parser, interpreter, target generators, reverse
  conversion, format conversion, and tests (`unilang_test.go`). The Go
  code is a single package at the repository root.
- `examples/`: sample sources (`.uni`) and every conversion result
- `docs/design.md`: design document and staged plan (Japanese, canonical)
- `docs/release-notes-v0.2.0-draft.md`: draft release notes, release
  procedure, and pending approvals (Japanese)
- `README.md`: Japanese README (canonical) / `README.en.md`: English README
- `CHANGELOG.md`: changelog (Japanese, canonical; Keep a Changelog format)
- `CONTRIBUTING.md` / `SECURITY.md`: contribution and vulnerability
  reporting guides (Japanese, canonical)
- `.github/workflows/`: CI (`ci.yml`) and tag-triggered releases
  (`release.yml`); dependency updates are proposed weekly by
  `.github/dependabot.yml`

## License

[MIT](LICENSE)
