// 📌 UniLang CLI（Rust単体バイナリ）
mod ast;
mod checkhelpers;
mod codegen;
mod formats;
mod gen2;
mod gen2prelude;
mod gencheck;
mod genruntime;
mod interp;
mod lexer;
mod lower;
mod parser;
mod prelude;
mod reserved;
mod reverse;
mod reverse_lang;
mod reverse_lang2;
mod runtimecheck;
mod transform;
mod typecheck;
mod typed;
mod update;

use std::process::ExitCode;

const VERSION: &str = "0.2.2";

const LANG_TARGETS: &[&str] = &[
    "python",
    "javascript",
    "typescript",
    "go",
    "ruby",
    "php",
    "rust",
    "java",
    "csharp",
    "kotlin",
    "swift",
    "c",
    "cpp",
];
const FORMAT_TARGETS: &[&str] = &["json", "yaml", "toml", "xml", "csv", "markdown", "html"];

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match run(&args) {
        Ok(()) => {
            // 💡 通常の成功終了時のみキャッシュ付き更新通知を stderr へ出す
            if let Some(cmd) = args.first() {
                if cmd != "self-update" && cmd != "--version" && cmd != "version" {
                    update::maybe_notify_update(VERSION);
                }
            }
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("エラー: {}", e);
            ExitCode::FAILURE
        }
    }
}

fn run(args: &[String]) -> Result<(), String> {
    if args.is_empty() {
        println!("使い方: unilang run <file.uni> / unilang convert --to <target> <file.uni> / unilang convert --from <format> <file> / unilang targets / unilang self-update [--check] / unilang --version");
        return Ok(());
    }
    match args[0].as_str() {
        "--version" | "version" => {
            println!("unilang {}", VERSION);
            Ok(())
        }
        "self-update" => update::run_self_update(&args[1..], VERSION),
        "targets" => {
            println!("言語: {}", LANG_TARGETS.join(", "));
            println!("形式: {}", FORMAT_TARGETS.join(", "));
            println!("逆変換: json, csv, yaml, toml, 全13言語（各言語は部分集合）");
            Ok(())
        }
        "run" => {
            if args.len() < 2 {
                return Err("ファイルを指定してください".to_string());
            }
            let src = std::fs::read_to_string(&args[1]).map_err(|e| e.to_string())?;
            let prog = parser::parse(&src)?;
            typecheck::check_program(&prog)?;
            let (out, _env, err) = interp::run_program(&prog);
            print!("{}", out);
            match err {
                Some(e) => Err(e),
                None => Ok(()),
            }
        }
        "convert" => {
            let mut to = String::new();
            let mut from = String::new();
            let mut out = String::new();
            let mut file = String::new();
            let rest = &args[1..];
            let mut i = 0;
            while i < rest.len() {
                match rest[i].as_str() {
                    "--to" => {
                        if i + 1 >= rest.len() {
                            return Err("--to には変換先を指定してください".to_string());
                        }
                        i += 1;
                        to = rest[i].clone();
                    }
                    "--from" => {
                        if i + 1 >= rest.len() {
                            return Err("--from には変換元を指定してください".to_string());
                        }
                        i += 1;
                        from = rest[i].clone();
                    }
                    "-o" => {
                        if i + 1 >= rest.len() {
                            return Err("-o には出力先ファイルを指定してください".to_string());
                        }
                        i += 1;
                        out = rest[i].clone();
                    }
                    _ => file = rest[i].clone(),
                }
                i += 1;
            }
            if file.is_empty() {
                return Err("ファイルを指定してください".to_string());
            }
            let src = std::fs::read_to_string(&file).map_err(|e| e.to_string())?;
            let result = if !from.is_empty() {
                formats::from_format(&from, &src)?
            } else {
                if to.is_empty() {
                    return Err("--to を指定してください".to_string());
                }
                let prog = parser::parse(&src)?;
                typecheck::check_program(&prog)?;
                if LANG_TARGETS.contains(&to.as_str()) {
                    codegen::generate(&prog, &to)?
                } else if FORMAT_TARGETS.contains(&to.as_str()) {
                    let (_out, env, err) = interp::run_program(&prog);
                    if let Some(e) = err {
                        return Err(e);
                    }
                    formats::convert_format(&env, &to)?
                } else {
                    return Err(format!("未対応の変換先です: {}", to));
                }
            };
            if !out.is_empty() {
                std::fs::write(&out, result).map_err(|e| e.to_string())?;
            } else {
                print!("{}", result);
            }
            Ok(())
        }
        other => Err(format!("不明なコマンドです: {}", other)),
    }
}
