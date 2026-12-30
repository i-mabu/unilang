# Changelog

All notable changes to this project will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

### Added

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
