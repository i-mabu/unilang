# Changelog

All notable changes to this project will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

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
