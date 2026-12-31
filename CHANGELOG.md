# Changelog

All notable changes to this project will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

### Added

- Reverse-conversion round-trip fixes and expansion: generated code
  for all 13 targets now round-trips (generate -> reverse -> rerun)
  for the representative programs covering fields/static/private,
  multiple inheritance, generics, multi-value `match`/`switch` arms
  (no `uniTruthy` residue), arithmetic, and `range`. Field
  initializers are preserved (null initializers become uninitialized
  declarations so type checking does not pin them to `null`), static
  fields/methods and dispatch through `_this` are restored, and
  lowering-target class-type `uniCheckType` checks are dropped where
  the dictionary representation cannot satisfy them. Handwritten-code
  expansion includes Python comprehensions/dict comprehensions/
  `sum(... for ...)`/`@staticmethod`/f-strings/`list(range(...))`,
  JavaScript template literals/`map`/`filter` assignment expansion/
  static methods/switch fallthrough/`Array.from({length: n})`,
  PHP casts and `Class::method` / `Class::$field`, and Ruby
  `instance_variable_*`/`send`/`attr_accessor`/implicit return/
  `map { |x| ... }`. Imports, `require`, goroutine/channel, and
  thread spawning remain explicit errors with reasons (UniLang has
  no module or goroutine/channel mechanism and no equivalent
  built-ins for the imported names).

- `switch` / `match` / `when` statements, `try` / `finally`
  (with or without `catch`), lambdas as general values with closure
  semantics (`apply(lambda(x) x + 1, 41)`, captures shared by box,
  per-iteration loop captures, field/static-field lambdas, async
  lambdas), and `struct` as a class alias, in the interpreter and
  all 13 generators. `break` inside a switch arm exits an enclosing
  loop, and `finally` is guaranteed across `return` / `break` /
  `continue` / throw on every target including C/C++/Rust.
- Generics runtime checks against supplied type arguments in the
  interpreter and generated code, plus natural typed generation with
  runtime checks on statically typed targets
  (TypeScript/Go/Rust/Java/C#/Kotlin/Swift/C/C++).
- Reverse conversion expansion: Python `match`/`finally`/`lambda`,
  JavaScript arrow functions and `switch`, Go `switch`/`struct`/
  methods/function literals, and brace-language
  `switch`/`match`/`when`/`finally`/`struct`/`impl`/`trait`/
  `interface`/static methods, including same-name class reopening
  (struct + impl) merging.
- Execution verification of Ruby/PHP/Java async output
  (Ruby 3.2, PHP 8.3, OpenJDK 21), matching the interpreter.

- Rust standalone binary (`rust/`) covering the same scope as the
  Go binary: run/convert/targets, 13 language targets, 7 formats,
  and reverse conversion from all 13 languages. Its only dependency
  is the `regex` crate; everything else is the Rust standard library.
  Build it with `cargo build --release` inside `rust/`.
- Reverse conversion from subsets of the remaining ten languages
  (TypeScript, Ruby, PHP, Rust, Java, C#, Kotlin, Swift, C, C++) to
  UniLang, including generated-code round-trips; unsupported constructs
  stop with an explicit error.
- Async generation for the remaining nine targets (Ruby, PHP, Rust,
  Java, C#, Kotlin, Swift, C, C++), so all 13 targets support
  `async fn` / `await` with lazy task semantics.
- Static members (`static fn`, `static let`), `private` methods, and
  multiple inheritance (linearized mixin lowering) in the interpreter
  and all 13 generators. Native-class targets
  (Python/JavaScript/TypeScript/Ruby/PHP) flatten inheritance to
  preserve linearization, static sharing, and private visibility;
  Rust static fields use `thread_local!` and Swift static fields use
  global variables.
- Declared instance fields in class bodies (`let x = 1`,
  `private let secret: int = 0`, initializer optional), initialized
  for the whole inheritance chain before `init`, with private access
  checked statically and at runtime, in the interpreter and all 13
  generators.
- Generics static type checking, type annotations
  (`let x: int`, `fn f<T>(x: T): T`), and type inference, checked on
  `run` and `convert`.

- Reverse conversion from Python, JavaScript, and Go subsets to UniLang
  (`convert --from python|javascript|go`); unsupported constructs stop
  with an explicit error.
- Async minimal spec: `async fn` / `await` with deterministic sequential
  semantics in the interpreter and Python/JavaScript/TypeScript/Go
  generation; other targets stop with an explicit error.
- Generics syntax (`fn f<T>(...)`, `class Box<T>`, `f<int>(...)`) with
  runtime erasure (preserved in TypeScript output).
- Class inheritance (`extends`, `super.init`, `super.method`) in the
  interpreter and all generators (native syntax or flattening lowering).

- Language generation for Kotlin, Swift, C, and C++ (13 languages total).
  C and C++ outputs are verified by execution with gcc/g++; Kotlin and
  Swift outputs are generation-checked only.
- Reverse conversion from YAML and TOML to UniLang (subset parsers;
  unsupported constructs stop with an explicit error).
- Classes (`class` / `this` / methods) and exceptions
  (`try` / `catch` / `throw`) in the interpreter and all generators.
  Async remains an explicit error because its meaning differs per target.
- Dictionary support and index assignment in Rust/Java/C# generation,
  and execution verification of the Java output.

### Fixed

- Declared instance fields (`let` / `private let` in a class body) were
  dropped by the runtime-check transform, so statically typed targets
  (TypeScript/Go/Rust/Java/C#/Kotlin/Swift/C/C++) generated constructors
  without field initializers and private-field keys; values silently
  became null. Verified by executing the static/private/multiple-
  inheritance/declared-field class sample with the official Kotlin,
  Swift, and C# toolchains.
- Top-level variables referenced from functions, methods, or field
  initializers were unreachable in generated code for the lowering
  targets (Go/Rust/Java/C#/Kotlin/Swift/C/C++ emitted them as
  main-local variables), Ruby, and PHP. They are now emitted as
  globals (Ruby `$name`, PHP `global` declarations), preserving
  definition-position initialization and later assignment.
- TOML output now emits nested dictionaries as `[a.b.c]` tables
  instead of stopping with an explicit error at two levels.
- Identifiers colliding with a target language's reserved words
  (for example `base` in C#, `object` in Kotlin, `type` in Go/Swift,
  `yield` in Python) are now renamed with a `_uni` suffix in that
  target's output, in both the Go and Rust binaries.
- Python/JavaScript/TypeScript/Ruby/PHP generation: `print`/`str`/`len`
  and string concatenation now format values like the interpreter
  (`true`/`false`/`null`, `[1, a]`, `{k: 3}`, instance fields,
  code-point `len`, argument-less `print`) via bundled `uni_str`-style
  helpers in both the Go and Rust generators; PHP dictionaries now
  emit associative arrays (`["k" => 3]`) instead of invalid `{...}`.
  Reverse conversion strips the helpers and maps the calls back.
  Note: an empty PHP dictionary and an empty list are both `[]`, so
  `print({})` shows `[]` in PHP output.
- Regenerated stale examples (`hello.go` missing `uniSetIndex`,
  `hello.cs` `ListOf`/`ListLit`, and other targets) with the current
  generators.
- C# generation: missing closing brace in `CallMethod` (class samples
  did not compile); regenerated stale `examples/hello.rs` / `hello.cs`.
- Rust generation: suppress panic-hook noise when exceptions are caught.
- TOML output now emits plain keys before tables so trailing keys are
  not absorbed into the preceding table.
- Java/C# generation: parentheses in `if`/`while` conditions and
  unreachable trailing `return` in functions.

## [0.1.0] - 2026-12-31

### Added

- UniLang language core: variables, arithmetic, string concatenation,
  comparison and logic, `if`/`else`, `while`, `for-in`, functions with
  recursion, lists, dictionaries, and built-ins
  (`print`, `len`, `range`, `str`, `int`, `push`).
- Interpreter and converter in a single static binary
  (`unilang run` / `convert` / `targets` / `--version`).
- Language generation for Python, JavaScript, TypeScript, Go, Ruby, PHP,
  Rust, Java, and C#.
- Format conversion to JSON, YAML, TOML, XML, CSV, Markdown, and HTML.
- Reverse conversion from JSON and CSV to UniLang.
- Examples with every conversion result, and tests verifying that the
  UniLang, Python, JavaScript, and Go runs produce identical output.
