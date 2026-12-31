# 🌐 UniLang

UniLang (Universal + Language) is a unified language whose single source
file (`.uni`) can be executed directly and converted to major programming
languages and data formats. It ships as one static binary built with the Go
standard library only — no Python, Node.js, or other runtime is required to
run UniLang itself.

[日本語 README](README.md)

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

Or build from source (Go 1.23+):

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

See [docs/design.md](docs/design.md) for the design and the staged plan.

## Repository layout

- `*.go` (root): lexer, parser, interpreter, target generators, reverse
  conversion, format conversion, and tests (`unilang_test.go`). The Go
  code is a single package at the repository root.
- `examples/`: sample sources (`.uni`) and every conversion result
- `docs/design.md`: design document and staged plan (Japanese, canonical)
- `README.md`: Japanese README (canonical) / `README.en.md`: English README
- `CHANGELOG.md`: changelog (Keep a Changelog format)

## License

[MIT](LICENSE)
