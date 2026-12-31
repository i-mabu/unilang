// 📌 各言語→UniLang 逆変換（部分集合パーサ）
// 💡 対応範囲は UniLang コア（変数・制御・関数・クラス・例外・非同期）に収まる部分集合のみ
// 💡 範囲外の構文は明示エラーで停止し、黙って意味を変えない
// 💡 変換結果は UniLang として再パースして検証する

use regex::{Captures, Regex};
use std::collections::HashSet;
use std::sync::OnceLock;

// 💡 正規表現を一度だけコンパイルして使い回す
macro_rules! static_re {
    ($name:ident, $pat:expr) => {
        fn $name() -> &'static Regex {
            static RE: OnceLock<Regex> = OnceLock::new();
            RE.get_or_init(|| Regex::new($pat).unwrap())
        }
    };
}

// 💡 キャプチャグループを文字列で取り出す（無ければ空文字）
fn cap(caps: &Captures<'_>, idx: usize) -> String {
    caps.get(idx)
        .map(|m| m.as_str().to_string())
        .unwrap_or_default()
}

// 💡 from_language は全13言語の部分集合を UniLang ソースへ変換する
pub fn from_language(lang: &str, src: &str) -> Result<String, String> {
    let out = match lang {
        "python" | "py" => python_to_uni(src)?,
        "javascript" | "js" => js_to_uni(src)?,
        "go" | "golang" => go_to_uni(src)?,
        "typescript" | "ts" => crate::reverse_lang2::typescript_to_uni(src)?,
        "ruby" | "rb" => crate::reverse_lang2::ruby_to_uni(src)?,
        "php" => crate::reverse_lang2::php_to_uni(src)?,
        "rust" | "rs" => crate::reverse_lang2::rust_to_uni(src)?,
        "java" => crate::reverse_lang2::java_to_uni(src)?,
        "csharp" | "cs" | "c#" => crate::reverse_lang2::csharp_to_uni(src)?,
        "kotlin" | "kt" => crate::reverse_lang2::kotlin_to_uni(src)?,
        "swift" => crate::reverse_lang2::swift_to_uni(src)?,
        "c" => crate::reverse_lang2::c_to_uni(src)?,
        "cpp" | "c++" | "cxx" => crate::reverse_lang2::cpp_to_uni(src)?,
        _ => {
            return Err(format!(
                "未対応の逆変換元です: {}（対応: json, csv, yaml, toml, python, javascript, go, typescript, ruby, php, rust, java, csharp, kotlin, swift, c, cpp）",
                lang
            ))
        }
    };
    if let Err(err) = crate::parser::parse(&out) {
        return Err(format!(
            "{}逆変換: 対応範囲外の構文が含まれています: {}",
            lang, err
        ));
    }
    Ok(out)
}

// 💡 replace_outside_strings は文字列リテラル外だけ正規表現置換する
fn replace_outside_strings(s: &str, re: &Regex, repl: &str) -> String {
    let bytes = s.as_bytes();
    let mut out = String::new();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'"' || bytes[i] == b'\'' {
            let quote = bytes[i];
            let mut j = i + 1;
            while j < bytes.len() && bytes[j] != quote {
                if bytes[j] == b'\\' {
                    j += 1;
                }
                j += 1;
            }
            if j < bytes.len() {
                j += 1;
            }
            out.push_str(&s[i..j]);
            i = j;
            continue;
        }
        let mut j = i;
        while j < bytes.len() && bytes[j] != b'"' && bytes[j] != b'\'' {
            j += 1;
        }
        out.push_str(&re.replace_all(&s[i..j], repl));
        i = j;
    }
    out
}

// 📌 Python 部分集合
static_re!(py_true_re, r"\bTrue\b");
static_re!(py_false_re, r"\bFalse\b");
static_re!(py_none_re, r"\bNone\b");
static_re!(py_and_re, r"\band\b");
static_re!(py_or_re, r"\bor\b");
static_re!(py_not_re, r"\bnot\s+");
static_re!(py_self_re, r"\bself\.");
static_re!(py_super_init_re, r"\bsuper\(\)\.__init__\(");
static_re!(py_super_re, r"\bsuper\(\)\.");
static_re!(py_def_re, r"^(async\s+)?def\s+(\w+)\s*\(([^)]*)\)\s*:$");
static_re!(py_class_re, r"^class\s+(\w+)(?:\((\w+)\))?\s*:$");
static_re!(py_if_re, r"^if\s+(.+):$");
static_re!(py_elif_re, r"^elif\s+(.+):$");
static_re!(py_while_re, r"^while\s+(.+):$");
static_re!(py_for_re, r"^for\s+(\w+)\s+in\s+(.+):$");
static_re!(py_except_re, r"^except(?:\s+[\w.]+)?(?:\s+as\s+(\w+))?\s*:$");
static_re!(
    py_assign_re,
    r#"^([A-Za-z_][\w.\[\]"']*)\s*(\+|-|\*|/)?=\s*([^=].*)$"#
);
static_re!(word_only_re, r"^\w+$");

fn python_to_uni(src: &str) -> Result<String, String> {
    let unsupported = [
        "import ",
        "from ",
        "lambda",
        "yield",
        "with ",
        "global ",
        "nonlocal ",
        "assert ",
        "del ",
        "@",
    ];
    let mut declared: HashSet<String> = HashSet::new();
    let mut stack: Vec<usize> = Vec::new();
    let mut out: Vec<String> = Vec::new();
    for (idx, raw) in src.split('\n').enumerate() {
        let line_no = idx + 1;
        let trimmed_right = raw.trim_end_matches([' ', '\t', '\r']);
        let content = trimmed_right.trim();
        if content.is_empty() || content.starts_with('#') {
            continue;
        }
        for u in unsupported {
            if content.starts_with(u) {
                return Err(format!(
                    "python逆変換: {}行目: \"{}\" は未対応です",
                    line_no,
                    u.trim()
                ));
            }
        }
        if content.contains(" for ") && content.starts_with('[') {
            return Err(format!(
                "python逆変換: {}行目: 内包表記は未対応です",
                line_no
            ));
        }
        let mut indent = trimmed_right.len() - trimmed_right.trim_start_matches(' ').len();
        let leading_len =
            trimmed_right.len() - trimmed_right.trim_start_matches([' ', '\t']).len();
        if trimmed_right[..leading_len].contains('\t') {
            indent = (trimmed_right.len() - trimmed_right.trim_start_matches('\t').len()) * 4;
        }
        // 💡 ブロックを閉じる
        while let Some(&top) = stack.last() {
            if indent >= top {
                break;
            }
            stack.pop();
            out.push(format!("{}}}", " ".repeat(indent)));
        }
        // 💡 else/elif/except は直前ブロックを閉じてから開く
        let is_branch = content.starts_with("else:")
            || content.starts_with("elif ")
            || content.starts_with("except")
            || content.starts_with("finally");
        if is_branch {
            if content.starts_with("finally") {
                return Err(format!(
                    "python逆変換: {}行目: finally は未対応です",
                    line_no
                ));
            }
            if let Some(&top) = stack.last() {
                if indent == top {
                    stack.pop();
                    out.push(format!("{}}}", " ".repeat(indent)));
                }
            }
        }
        let (conv, opens) = python_line(content, &mut declared, line_no)?;
        if !conv.is_empty() {
            out.push(format!("{}{}", " ".repeat(indent), conv));
        }
        if opens {
            // 💡 次行のインデントがこの値より大きい間ブロック内とみなすため
            // 💡 実際の子インデントで上書きする
            stack.push(indent + 4);
        }
    }
    while stack.pop().is_some() {
        out.push("}".to_string());
    }
    Ok(out.join("\n") + "\n")
}

fn python_expr(s: &str) -> String {
    let s = replace_outside_strings(s, py_true_re(), "true");
    let s = replace_outside_strings(&s, py_false_re(), "false");
    let s = replace_outside_strings(&s, py_none_re(), "null");
    let s = replace_outside_strings(&s, py_and_re(), "&&");
    let s = replace_outside_strings(&s, py_or_re(), "||");
    let s = replace_outside_strings(&s, py_not_re(), "!");
    let s = replace_outside_strings(&s, py_self_re(), "this.");
    let s = replace_outside_strings(&s, py_super_init_re(), "super.init(");
    replace_outside_strings(&s, py_super_re(), "super.")
}

fn python_line(
    content: &str,
    declared: &mut HashSet<String>,
    _line_no: usize,
) -> Result<(String, bool), String> {
    if let Some(m) = py_def_re().captures(content) {
        let mut name = cap(&m, 2);
        if name == "__init__" {
            name = "init".to_string();
        }
        let mut params: Vec<String> = Vec::new();
        let params_src = cap(&m, 3);
        if !params_src.trim().is_empty() {
            for p in params_src.split(',') {
                let mut p = p.trim().to_string();
                if p == "self" {
                    continue;
                }
                if let Some(i) = p.find(['=', ':']) {
                    p = p[..i].trim().to_string();
                }
                declared.insert(p.clone());
                params.push(p);
            }
        }
        let prefix = if cap(&m, 1).is_empty() {
            "fn "
        } else {
            "async fn "
        };
        return Ok((
            format!("{}{}({}) {{", prefix, name, params.join(", ")),
            true,
        ));
    }
    if let Some(m) = py_class_re().captures(content) {
        let parent = cap(&m, 2);
        let ext = if !parent.is_empty() && parent != "object" {
            format!(" extends {}", parent)
        } else {
            String::new()
        };
        return Ok((format!("class {}{} {{", cap(&m, 1), ext), true));
    }
    if let Some(m) = py_if_re().captures(content) {
        return Ok((format!("if {} {{", python_expr(&cap(&m, 1))), true));
    }
    if let Some(m) = py_elif_re().captures(content) {
        return Ok((
            format!("else {{ if {} {{", python_expr(&cap(&m, 1))),
            true,
        ));
    }
    if content == "else:" {
        return Ok(("else {".to_string(), true));
    }
    if let Some(m) = py_while_re().captures(content) {
        return Ok((format!("while {} {{", python_expr(&cap(&m, 1))), true));
    }
    if let Some(m) = py_for_re().captures(content) {
        let var = cap(&m, 1);
        declared.insert(var.clone());
        return Ok((
            format!("for {} in {} {{", var, python_expr(&cap(&m, 2))),
            true,
        ));
    }
    if content == "try:" {
        return Ok(("try {".to_string(), true));
    }
    if let Some(m) = py_except_re().captures(content) {
        let mut v = cap(&m, 1);
        if v.is_empty() {
            v = "_e".to_string();
        }
        declared.insert(v.clone());
        return Ok((format!("catch {} {{", v), true));
    }
    if content == "pass" {
        return Ok(("let _pass = null".to_string(), false));
    }
    if let Some(rest) = content.strip_prefix("raise ") {
        let mut rest = rest.trim().to_string();
        if rest.starts_with("Exception(") && rest.ends_with(')') {
            rest = rest["Exception(".len()..rest.len() - 1].to_string();
        }
        return Ok((format!("throw {}", python_expr(&rest)), false));
    }
    if let Some(rest) = content.strip_prefix("return") {
        let rest = rest.trim();
        if rest.is_empty() {
            return Ok(("return null".to_string(), false));
        }
        return Ok((format!("return {}", python_expr(rest)), false));
    }
    if content == "break" || content == "continue" {
        return Ok((content.to_string(), false));
    }
    if let Some(m) = py_assign_re().captures(content) {
        let target = python_expr(&cap(&m, 1));
        let op = cap(&m, 2);
        let val = python_expr(&cap(&m, 3));
        if !op.is_empty() {
            return Ok((format!("{} = {} {} {}", target, target, op, val), false));
        }
        if word_only_re().is_match(&target) && !declared.contains(&target) {
            declared.insert(target.clone());
            return Ok((format!("let {} = {}", target, val), false));
        }
        return Ok((format!("{} = {}", target, val), false));
    }
    Ok((python_expr(content), false))
}

// 📌 JavaScript 部分集合
static_re!(js_console_re, r"\bconsole\.log\(");
static_re!(js_strict_eq_re, r"===");
static_re!(js_strict_ne_re, r"!==");
static_re!(js_new_re, r"\bnew\s+(\w+)\(");
static_re!(js_super_re, r"\bsuper\(");
static_re!(js_decl_re, r"^(?:let|const|var)\s+");
static_re!(js_async_fn_re, r"^async\s+function\s+");
static_re!(js_fn_re, r"^function\s+");
static_re!(
    js_for_of_re,
    r"^for\s*\(\s*(?:let|const|var)\s+(\w+)\s+of\s+([^)]+)\)\s*\{(.*)$"
);
static_re!(js_catch_re, r"catch\s*\(\s*(\w+)\s*\)");
static_re!(
    js_method_body_re,
    r"^(async\s+)?(\w+)\s*\(([^)]*)\)\s*\{(.*)\}$"
);
static_re!(js_method_open_re, r"^(async\s+)?(\w+)\s*\(([^)]*)\)\s*\{$");

fn js_to_uni(src: &str) -> Result<String, String> {
    if src.contains('`') {
        return Err("javascript逆変換: テンプレートリテラルは未対応です".to_string());
    }
    if src.contains("=>") {
        return Err("javascript逆変換: アロー関数は未対応です".to_string());
    }
    let mut out: Vec<String> = Vec::new();
    let mut in_class: i32 = 0;
    let mut class_depth: i32 = 0;
    for (idx, raw) in src.split('\n').enumerate() {
        let line_no = idx + 1;
        let content = raw.trim();
        if content.is_empty() || content.starts_with("//") {
            continue;
        }
        for u in ["import ", "export ", "switch", "do {"] {
            if content.starts_with(u) {
                return Err(format!(
                    "javascript逆変換: {}行目: \"{}\" は未対応です",
                    line_no,
                    u.trim()
                ));
            }
        }
        let indent = &raw[..raw.len() - raw.trim_start_matches([' ', '\t']).len()];
        let mut s = content.to_string();
        s = replace_outside_strings(&s, js_console_re(), "print(");
        s = replace_outside_strings(&s, js_strict_eq_re(), "==");
        s = replace_outside_strings(&s, js_strict_ne_re(), "!=");
        s = replace_outside_strings(&s, js_new_re(), "$1(");
        s = replace_outside_strings(&s, js_super_re(), "super.init(");
        // 💡 宣言・関数
        s = js_decl_re().replace_all(&s, "let ").into_owned();
        s = js_async_fn_re().replace_all(&s, "async fn ").into_owned();
        s = js_fn_re().replace_all(&s, "fn ").into_owned();
        // 💡 for-of
        if let Some(m) = js_for_of_re().captures(&s) {
            s = format!(
                "for {} in {} {{{}",
                cap(&m, 1),
                cap(&m, 2).trim(),
                cap(&m, 3)
            );
        }
        // 💡 catch (e) → catch e
        s = js_catch_re().replace_all(&s, "catch $1").into_owned();
        // 💡 クラス内メソッド
        if in_class > 0 {
            let body_match = js_method_body_re()
                .captures(&s)
                .filter(|m| !cap(m, 4).trim().is_empty());
            if let Some(m) = body_match {
                let mut name = cap(&m, 2);
                if name == "constructor" {
                    name = "init".to_string();
                }
                let prefix = if cap(&m, 1).is_empty() {
                    "fn "
                } else {
                    "async fn "
                };
                let body_src = cap(&m, 4);
                let body_trimmed = body_src.trim();
                let body = body_trimmed
                    .strip_suffix(';')
                    .unwrap_or(body_trimmed)
                    .trim()
                    .to_string();
                s = format!("{}{}({}) {{ {} }}", prefix, name, cap(&m, 3), body);
            } else if let Some(m) = js_method_open_re().captures(&s) {
                let mut name = cap(&m, 2);
                if name == "constructor" {
                    name = "init".to_string();
                }
                let prefix = if cap(&m, 1).is_empty() {
                    "fn "
                } else {
                    "async fn "
                };
                s = format!("{}{}({}) {{", prefix, name, cap(&m, 3));
            }
        }
        if s.starts_with("class ") {
            in_class += 1;
            class_depth = 0;
        }
        if in_class > 0 {
            class_depth += s.matches('{').count() as i32 - s.matches('}').count() as i32;
        }
        // 💡 末尾セミコロン除去（UniLangでも可だが揃える）
        let s = s.strip_suffix(';').unwrap_or(&s).to_string();
        out.push(format!("{}{}", indent, s));
        if in_class > 0 && class_depth <= 0 {
            in_class = 0;
        }
    }
    Ok(out.join("\n") + "\n")
}

// 📌 Go 部分集合
static_re!(go_main_re, r"^func\s+main\s*\(\s*\)\s*\{$");
static_re!(go_println_re, r"\bfmt\.Println\(");
static_re!(go_nil_re, r"\bnil\b");
static_re!(go_map_re, r"map\[string\]any\{");
static_re!(
    go_func_re,
    r"^func\s+(\w+)\s*\(([^)]*)\)\s*(?:[\w\[\]]+\s*)?\{$"
);
static_re!(
    go_for_range_re,
    r"^for\s+(?:_\s*,\s*)?(\w+)\s*:=\s*range\s+([^{]+)\{(.*)$"
);
static_re!(go_for_cond_re, r"^for\s+(.+)\s*\{$");
static_re!(go_var_re, r"^var\s+(\w+)(?:\s+[\w\[\]]+)?\s*=\s*(.+)$");
static_re!(go_short_decl_re, r"^(\w+)\s*:=\s*(.+)$");
static_re!(go_compound_re, r"^([\w.\[\]]+)\s*(\+|-|\*|/)=\s*(.+)$");

fn go_to_uni(src: &str) -> Result<String, String> {
    let mut out: Vec<String> = Vec::new();
    let mut declared: HashSet<String> = HashSet::new();
    let mut in_import = false;
    let mut main_depth: i32 = -1;
    let mut depth: i32 = 0;
    for (idx, raw) in src.split('\n').enumerate() {
        let line_no = idx + 1;
        let content = raw.trim();
        if content.is_empty() || content.starts_with("//") {
            continue;
        }
        if content.starts_with("package ") {
            continue;
        }
        if content == "import (" {
            in_import = true;
            continue;
        }
        if in_import {
            if content == ")" {
                in_import = false;
            }
            continue;
        }
        if content.starts_with("import ") {
            continue;
        }
        for u in [
            "go ", "defer ", "select", "switch", "type ", "chan ", "struct",
        ] {
            if content.starts_with(u) {
                return Err(format!(
                    "go逆変換: {}行目: \"{}\" は未対応です",
                    line_no,
                    u.trim()
                ));
            }
        }
        let opens = content.matches('{').count() as i32 - content.matches('}').count() as i32;
        // 💡 func main の外枠を外す
        if go_main_re().is_match(content) {
            main_depth = depth;
            depth += 1;
            continue;
        }
        if main_depth >= 0 && depth == main_depth + 1 && content == "}" {
            main_depth = -1;
            depth -= 1;
            continue;
        }
        depth += opens;
        let indent = &raw[..raw.len() - raw.trim_start_matches([' ', '\t']).len()];
        let mut s = content.to_string();
        s = replace_outside_strings(&s, go_println_re(), "print(");
        s = replace_outside_strings(&s, go_nil_re(), "null");
        if s.contains("[]any{") {
            s = s.replacen("[]any{", "[", 1);
            if let Some(i) = s.rfind('}') {
                s = format!("{}]{}", &s[..i], &s[i + 1..]);
            }
        }
        s = replace_outside_strings(&s, go_map_re(), "{");
        // 💡 関数宣言（型を落とす）
        if let Some(m) = go_func_re().captures(&s) {
            let mut params: Vec<String> = Vec::new();
            let params_src = cap(&m, 2);
            if !params_src.trim().is_empty() {
                for p in params_src.split(',') {
                    if let Some(first) = p.trim().split_whitespace().next() {
                        declared.insert(first.to_string());
                        params.push(first.to_string());
                    }
                }
            }
            s = format!("fn {}({}) {{", cap(&m, 1), params.join(", "));
            out.push(format!("{}{}", indent, s));
            continue;
        }
        // 💡 for range
        if let Some(m) = go_for_range_re().captures(&s) {
            let var = cap(&m, 1);
            declared.insert(var.clone());
            s = format!("for {} in {} {{{}", var, cap(&m, 2).trim(), cap(&m, 3));
            out.push(format!("{}{}", indent, s));
            continue;
        }
        if s == "for {" {
            s = "while true {".to_string();
            out.push(format!("{}{}", indent, s));
            continue;
        }
        if let Some(m) = go_for_cond_re().captures(&s) {
            if !cap(&m, 1).contains(';') {
                s = format!("while {} {{", cap(&m, 1));
                out.push(format!("{}{}", indent, s));
                continue;
            }
        }
        // 💡 var 宣言
        if let Some(m) = go_var_re().captures(&s) {
            let name = cap(&m, 1);
            declared.insert(name.clone());
            s = format!("let {} = {}", name, cap(&m, 2));
            out.push(format!("{}{}", indent, s));
            continue;
        }
        // 💡 := 宣言
        if let Some(m) = go_short_decl_re().captures(&s) {
            let name = cap(&m, 1);
            if declared.contains(&name) {
                s = format!("{} = {}", name, cap(&m, 2));
            } else {
                declared.insert(name.clone());
                s = format!("let {} = {}", name, cap(&m, 2));
            }
            out.push(format!("{}{}", indent, s));
            continue;
        }
        // 💡 複合代入
        if let Some(m) = go_compound_re().captures(&s) {
            s = format!(
                "{} = {} {} {}",
                cap(&m, 1),
                cap(&m, 1),
                cap(&m, 2),
                cap(&m, 3)
            );
        }
        out.push(format!("{}{}", indent, s));
    }
    Ok(out.join("\n") + "\n")
}
