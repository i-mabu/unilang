# 🌐 UniLang

UniLang (Universal + Language) is a unified language whose single source
file (`.uni`) can be executed directly and converted to major programming
languages and data formats. It ships as one static binary built with the Go
standard library only — no Python, Node.js, or other runtime is required to
run UniLang itself. The same scope is also available as a Rust standalone
binary under `rust/` (see [Install](#install)); both binaries accept the
same commands and produce the same output.

[日本語 README](README.ja.md)

## Features

- **Language generation (13)**: Python, JavaScript, TypeScript, Go, Ruby,
  PHP, Rust, Java, C#, Kotlin, Swift, C, C++
- **Format conversion (7)**: JSON, YAML, TOML, XML, CSV, Markdown, HTML
- **Reverse conversion**: JSON / CSV / YAML / TOML → UniLang, and subsets
  of all 13 languages → UniLang (including generated code round-trips)
- **Language core**: variables, arithmetic, string concatenation,
  comparison and logic, `if`/`else`, `while`, `for-in`, functions
  (recursion included), lists, dictionaries, and built-ins
  (`print`, `len`, `range`, `str`, `int`, `push`), classes with
  inheritance including multiple inheritance, static members,
  `private` methods and fields (`private let x: int = 0`), exceptions (`try` / `catch` / `finally` / `throw`), `switch` / `match` /
  `when`, let-bound lambdas (`let f = lambda(x) x + 1`), `struct` as a
  class alias, generics with static type checking and runtime checks
  (`fn f<T>(x: T): T`), type annotations and
  inference, and async (`async fn` / `await`, deterministic sequential
  semantics, all 13 targets)
- **Single binary**: the Go binary is statically linked, standard library
  only, and cross-built for Linux / Windows / macOS. A Rust standalone
  binary (`rust/`) covering the same scope is also provided; its only
  dependency is the `regex` crate (used for reverse conversion), and
  everything else is the Rust standard library

## Install

Download the binary for your platform from the
[Releases](https://github.com/i-mabu/unilang/releases) page and place it on
your `PATH`. Verify the download against `SHA256SUMS` if you like.

Or build the Go binary from source (Go 1.23+):

```sh
CGO_ENABLED=0 go build -o unilang .
```

Or build the Rust standalone binary from source (stable Rust toolchain).
Its only dependency is the `regex` crate; everything else is the Rust
standard library:

```sh
cd rust
cargo build --release
```

The resulting binary is `rust/target/release/unilang`
(`unilang.exe` on Windows). It supports the same `run` / `convert` /
`targets` / `--version` commands, the same 13 language targets and
7 formats, and reverse conversion from all 13 languages, with the same
limitations as the Go binary.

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

- Reverse conversion covers subsets of all 13 languages; unsupported
  constructs stop with an explicit error. Imports/`require`,
  goroutine/channel, and thread spawning are explicit errors because
  UniLang has no module or goroutine/channel mechanism. Python
  comprehensions, JavaScript template literals and `map`/`filter`
  assignment forms, and similar handwritten constructs are expanded
  to loops/concatenation where the meaning is preserved.
- Async generation supports all 13 targets (`async fn init` is an
  explicit error on the nine lowering targets). Generics are checked
  statically and also at runtime against the supplied type arguments;
  statically typed targets emit natural typed code with runtime checks.
  Inline lambdas are general values with closure semantics on all
  13 targets; `break` inside a switch arm exits an enclosing loop,
  and `finally` runs across `return` / `break` / `continue` / throw.
- Static/private/multiple-inheritance classes and declared instance
  fields (`let` / `private let` in a class body) generate for all 13
  targets. Native-class targets (Python/JavaScript/TypeScript/Ruby/PHP)
  flatten inheritance to preserve linearization, static sharing, and
  private visibility; Rust static fields use `thread_local!` and Swift
  static fields use global variables. `async fn init` in such classes
  is an explicit error.
- Rust, Java, C#, Kotlin, Swift, C, and C++ output includes a small
  generic value runtime. All 13 language outputs are verified by
  execution for the hello/class/inheritance samples (Kotlin, Swift,
  Rust, and C# verified with official toolchains on 2026-12-31,
  including static/private/multiple-inheritance/declared-field
  classes for Kotlin, Swift, and C#).
- Identifiers that collide with a target language's reserved words
  (for example `base` in C# or `object` in Kotlin) are renamed with a
  `_uni` suffix in that target's output only.

See [design.md](design.md) for the design and the staged plan.

## License

[MIT](LICENSE)
