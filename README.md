# 🌐 UniLang

UniLang (Universal + Language) is a unified language whose single source
file (`.uni`) can be executed directly and converted to major programming
languages and data formats. It ships as one static binary built with the Go
standard library only — no Python, Node.js, or other runtime is required to
run UniLang itself.

[日本語 README](README.ja.md)

## Features

- **Language generation (9)**: Python, JavaScript, TypeScript, Go, Ruby,
  PHP, Rust, Java, C#
- **Format conversion (7)**: JSON, YAML, TOML, XML, CSV, Markdown, HTML
- **Reverse conversion**: JSON → UniLang, CSV → UniLang
- **Language core**: variables, arithmetic, string concatenation,
  comparison and logic, `if`/`else`, `while`, `for-in`, functions
  (recursion included), lists, dictionaries, and built-ins
  (`print`, `len`, `range`, `str`, `int`, `push`)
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

- Kotlin, Swift, C, and C++ generation are not yet supported.
- YAML/TOML reverse conversion and per-language → UniLang conversion are
  not yet supported.
- Classes, exceptions, async, and generics stop with an explicit error
  instead of being silently converted with changed meaning.
- Rust, Java, and C# output includes a small generic value runtime;
  execution of those outputs is not yet verified in CI.

See [design.md](design.md) for the design and the staged plan.

## License

[MIT](LICENSE)
