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

// 💡 matching_close_bytes は s[open] の開き括弧に対応する閉じ括弧の位置を返す
fn matching_close_bytes(s: &str, open: usize) -> Option<usize> {
    let bytes = s.as_bytes();
    let close = match bytes[open] {
        b'(' => b')',
        b'[' => b']',
        b'{' => b'}',
        _ => return None,
    };
    let mut depth = 0i64;
    let mut i = open;
    while i < bytes.len() {
        let c = bytes[i];
        if c == b'"' || c == b'\'' || c == b'`' {
            i += 1;
            while i < bytes.len() && bytes[i] != c {
                if bytes[i] == b'\\' {
                    i += 1;
                }
                i += 1;
            }
            i += 1;
            continue;
        }
        if c == bytes[open] {
            depth += 1;
        }
        if c == close {
            depth -= 1;
            if depth == 0 {
                return Some(i);
            }
        }
        i += 1;
    }
    None
}

// 💡 split_top_bytes は括弧・文字列を考慮して区切り文字で分ける
fn split_top_bytes(s: &str, sep: u8) -> Vec<String> {
    let bytes = s.as_bytes();
    let mut parts = Vec::new();
    let mut depth = 0i64;
    let mut start = 0usize;
    let mut i = 0usize;
    while i < bytes.len() {
        let c = bytes[i];
        if c == b'"' || c == b'\'' || c == b'`' {
            i += 1;
            while i < bytes.len() && bytes[i] != c {
                if bytes[i] == b'\\' {
                    i += 1;
                }
                i += 1;
            }
            i += 1;
            continue;
        }
        match c {
            b'(' | b'[' | b'{' => depth += 1,
            b')' | b']' | b'}' => depth -= 1,
            _ => {
                if c == sep && depth == 0 {
                    parts.push(s[start..i].trim().to_string());
                    start = i + 1;
                }
            }
        }
        i += 1;
    }
    parts.push(s[start..].trim().to_string());
    parts
}

// 💡 brace_delta_bytes は文字列外の { } の差を返す
fn brace_delta_bytes(s: &str) -> i64 {
    let bytes = s.as_bytes();
    let mut d = 0i64;
    let mut i = 0usize;
    while i < bytes.len() {
        let c = bytes[i];
        if c == b'"' || c == b'\'' || c == b'`' {
            i += 1;
            while i < bytes.len() && bytes[i] != c {
                if bytes[i] == b'\\' {
                    i += 1;
                }
                i += 1;
            }
            i += 1;
            continue;
        }
        if c == b'{' {
            d += 1;
        }
        if c == b'}' {
            d -= 1;
        }
        i += 1;
    }
    d
}

// 💡 rewrite_uni_add は生成ヘルパー uni_add(a, b) / uniAdd(a, b) を (a + b) へ戻す
fn rewrite_uni_add(s: &str, name: &str) -> String {
    let mut s = s.to_string();
    loop {
        let bytes = s.as_bytes().to_vec();
        let needle = format!("{}(", name);
        let mut idx: Option<usize> = None;
        let mut i = 0usize;
        while i + needle.len() <= bytes.len() {
            let c = bytes[i];
            if c == b'"' || c == b'\'' {
                i += 1;
                while i < bytes.len() && bytes[i] != c {
                    if bytes[i] == b'\\' {
                        i += 1;
                    }
                    i += 1;
                }
                i += 1;
                continue;
            }
            if s[i..].starts_with(&needle)
                && (i == 0 || !(bytes[i - 1] == b'_' || bytes[i - 1].is_ascii_alphanumeric()))
            {
                idx = Some(i);
                break;
            }
            i += 1;
        }
        let Some(idx) = idx else { return s };
        let open = idx + name.len();
        let Some(close) = matching_close_bytes(&s, open) else {
            return s;
        };
        let args = split_top_bytes(&s[open + 1..close], b',');
        if args.len() != 2 {
            return s;
        }
        s = format!("{}({} + {}){}", &s[..idx], args[0], args[1], &s[close + 1..]);
    }
}

// 💡 rename_uni_calls は生成ヘルパー呼び出し名を UniLang 組み込み名へ戻す
fn rename_uni_calls(s: &str, pairs: &[(&str, &str)]) -> String {
    let mut s = s.to_string();
    for (from, to) in pairs {
        let re = Regex::new(&format!(r"\b{}\(", from)).unwrap();
        s = replace_outside_strings(&s, &re, &format!("{}(", to));
    }
    s
}

// 💡 strip_python_uni_helpers は生成 Python の uni_* ヘルパー定義を取り除き、
// 💡 呼び出しを print/str/len/+ へ戻す（生成コード検出時のみ）
fn strip_python_uni_helpers(src: &str) -> String {
    if !src.contains("def uni_str(") {
        return src.to_string();
    }
    let def_re = Regex::new(r"^def uni_(?:str|print|len|add)\(").unwrap();
    let mut out: Vec<String> = Vec::new();
    let mut skipping = false;
    for line in src.split('\n') {
        let trimmed = line.trim();
        if def_re.is_match(trimmed) {
            skipping = true;
            continue;
        }
        if skipping {
            if trimmed.is_empty() || line.starts_with(' ') || line.starts_with('\t') {
                continue;
            }
            skipping = false;
        }
        let line = rewrite_uni_add(line, "uni_add");
        let line = rename_uni_calls(
            &line,
            &[("uni_print", "print"), ("uni_str", "str"), ("uni_len", "len")],
        );
        out.push(line);
    }
    out.join("\n")
}

// 💡 strip_js_uni_helpers は生成 JavaScript の uni* ヘルパー定義を取り除き、
// 💡 呼び出しを print/str/len/+ へ戻す（生成コード検出時のみ）
fn strip_js_uni_helpers(src: &str) -> String {
    if !src.contains("function uniStr(") {
        return src.to_string();
    }
    let def_re = Regex::new(r"^function uni(?:Str|Print|Len|Add)\(").unwrap();
    let mut out: Vec<String> = Vec::new();
    let mut skip_depth: i64 = -1;
    for line in src.split('\n') {
        let trimmed = line.trim();
        if skip_depth >= 0 {
            skip_depth += brace_delta_bytes(line);
            if skip_depth <= 0 {
                skip_depth = -1;
            }
            continue;
        }
        if def_re.is_match(trimmed) {
            skip_depth = brace_delta_bytes(line);
            if skip_depth <= 0 {
                skip_depth = -1;
            }
            continue;
        }
        let line = rewrite_uni_add(line, "uniAdd");
        let line = rename_uni_calls(
            &line,
            &[("uniPrint", "print"), ("uniStr", "str"), ("uniLen", "len")],
        );
        out.push(line);
    }
    out.join("\n")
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
    let src_owned = strip_python_uni_helpers(src);
    let src = src_owned.as_str();
    let unsupported = [
        "import ",
        "from ",
        "yield",
        "with ",
        "global ",
        "nonlocal ",
        "assert ",
        "del ",
        "@",
    ];
    let mut declared: HashSet<String> = HashSet::new();
    let mut stack: Vec<(usize, usize)> = Vec::new(); // (indent, parent)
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
        let is_branch = content.starts_with("else:")
            || content.starts_with("elif ")
            || content.starts_with("except")
            || content.starts_with("finally")
            || content.starts_with("case ");
        if is_branch {
            // 💡 対応するブロックだけ閉じる（外側は残す）
            while let Some(&(_, parent)) = stack.last() {
                if parent <= indent {
                    break;
                }
                stack.pop();
                out.push(format!("{}}}", " ".repeat(indent)));
            }
            if let Some(&(_, parent)) = stack.last() {
                if parent == indent {
                    stack.pop();
                    out.push(format!("{}}}", " ".repeat(indent)));
                }
            }
        } else {
            // 💡 ブロックを閉じる
            while let Some(&(top, _)) = stack.last() {
                if indent >= top {
                    break;
                }
                stack.pop();
                out.push(format!("{}}}", " ".repeat(indent)));
            }
        }
        let (conv, opens) = python_line(content, &mut declared, line_no)?;
        if !conv.is_empty() {
            out.push(format!("{}{}", " ".repeat(indent), conv));
        }
        if opens {
            // 💡 次行のインデントがこの値より大きい間ブロック内とみなすため
            // 💡 実際の子インデントで上書きする
            stack.push((indent + 4, indent));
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
    line_no: usize,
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
    if content == "finally:" {
        return Ok(("finally {".to_string(), true));
    }
    if content.starts_with("match ") && content.ends_with(':') {
        let inner = content[6..content.len() - 1].trim();
        return Ok((format!("switch {} {{", python_expr(inner)), true));
    }
    if content.starts_with("case ") && content.ends_with(':') {
        let pat = content[5..content.len() - 1].trim();
        if pat == "_" {
            return Ok(("default {".to_string(), true));
        }
        let vals: Vec<String> = pat
            .split('|')
            .map(|v| python_expr(v.trim()))
            .collect();
        return Ok((format!("case {} {{", vals.join(", ")), true));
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
        if cap(&m, 3).contains(".args[0] if ") {
            return Ok((format!("{} = _ex", cap(&m, 1)), false));
        }
        // 💡 lambda 代入 → 名前付き関数
        let rhs = cap(&m, 3);
        if rhs.trim().starts_with("lambda") {
            let rest = rhs.trim().strip_prefix("lambda").unwrap().trim();
            let Some(ci) = rest.find(':') else {
                return Err(format!(
                    "python逆変換: {}行目: lambda の形式が未対応です",
                    line_no
                ));
            };
            let params = rest[..ci].trim();
            let body = python_expr(rest[ci + 1..].trim());
            return Ok((
                format!("fn {}({}) {{ return {} }}", cap(&m, 1), params, body),
                false,
            ));
        }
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

static_re!(
    js_arrow_re,
    r"^(?:let|const|var)\s+(\w+)\s*=\s*(?:async\s*)?\(([^)]*)\)\s*=>\s*(.+)$"
);
static_re!(js_switch_re, r"^switch\s*\((.+)\)\s*\{$");
static_re!(js_field_init_re, r"^(?:static\s+)?(\w+)\s*=\s*(.+);$");
static_re!(js_field_re, r"^(?:static\s+)?(\w+);$");
static_re!(js_case_re, r"^case\s+(.+):$");

fn js_to_uni(src: &str) -> Result<String, String> {
    let src_owned = strip_js_uni_helpers(src);
    let src = src_owned.as_str();
    if src.contains('`') {
        return Err("javascript逆変換: テンプレートリテラルは未対応です".to_string());
    }
    let mut out: Vec<String> = Vec::new();
    let mut in_class: i32 = 0;
    let mut switch_depth: i32 = -1;
    let mut arm_open = false;
    let mut class_depth: i32 = 0;
    for (idx, raw) in src.split('\n').enumerate() {
        let line_no = idx + 1;
        let content = raw.trim();
        if content.is_empty() || content.starts_with("//") {
            continue;
        }
        for u in ["import ", "export ", "do {"] {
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
        // 💡 クラス内フィールド宣言 name = value;
        if in_class > 0 && class_depth == 1 {
            if let Some(m) = js_field_init_re().captures(content) {
                out.push(format!("{}let {} = {}", indent, cap(&m, 1), cap(&m, 2)));
                continue;
            }
            if let Some(m) = js_field_re().captures(content) {
                out.push(format!("{}let {}", indent, cap(&m, 1)));
                continue;
            }
        }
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
        // 💡 アロー関数代入 → 名前付き関数
        if let Some(m) = js_arrow_re().captures(content) {
            let body_src = cap(&m, 3);
            let body = body_src.trim().strip_suffix(';').unwrap_or(body_src.trim());
            let converted = if body.starts_with('{') {
                format!("fn {}({}) {}", cap(&m, 1), cap(&m, 2), body)
            } else {
                format!("fn {}({}) {{ return {} }}", cap(&m, 1), cap(&m, 2), body)
            };
            out.push(format!("{}{}", indent, converted));
            continue;
        }
        // 💡 switch/case/default
        if let Some(m) = js_switch_re().captures(&s) {
            switch_depth = 0;
            s = format!("switch {} {{", cap(&m, 1));
        } else if switch_depth >= 0 {
            if let Some(m) = js_case_re().captures(&s) {
                if arm_open {
                    out.push(format!("{}}}", indent));
                }
                s = format!("case {} {{", cap(&m, 1));
                arm_open = true;
            } else if s == "default:" {
                if arm_open {
                    out.push(format!("{}}}", indent));
                }
                s = "default {".to_string();
                arm_open = true;
            } else if s == "}" && switch_depth == 0 {
                if arm_open {
                    out.push(format!("{}}}", indent));
                    arm_open = false;
                }
                switch_depth = -1;
            } else {
                switch_depth += s.matches('{').count() as i32 - s.matches('}').count() as i32;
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
    r"^func\s+(\w+)(?:\[[^\]]*\])?\s*\(([^)]*)\)\s*(?:[\w\[\]<>., ]+?\s*)?\{$"
);
static_re!(
    go_for_range_re,
    r"^for\s+(?:_\s*,\s*)?(\w+)\s*:=\s*range\s+([^{]+)\{(.*)$"
);
static_re!(go_for_cond_re, r"^for\s+(.+)\s*\{$");
static_re!(go_var_re, r"^var\s+(\w+)(?:\s+[\w\[\]<>., ]+?)?\s*=\s*(.+)$");
static_re!(go_short_decl_re, r"^(\w+)\s*:=\s*(.+)$");
static_re!(go_compound_re, r"^([\w.\[\]]+)\s*(\+|-|\*|/)=\s*(.+)$");

static_re!(go_struct_re, r"^type\s+(\w+)\s+struct\s*\{$");
static_re!(
    go_method_re,
    r"^func\s*\(\s*\w+\s+\*?(\w+)\)\s+(\w+)\s*\(([^)]*)\)\s*(?:[\w\[\]]+\s*)?\{$"
);
static_re!(go_switch_re, r"^switch\s+(.+)\s*\{$");
static_re!(go_case_re, r"^case\s+(.+):$");
static_re!(
    go_funclit_re,
    r"^(\w+)\s*:=\s*func\s*\(([^)]*)\)\s*(?:[\w\[\]]+\s*)?\{$"
);

fn go_to_uni(src: &str) -> Result<String, String> {
    let src_owned = go_prescan_generated(src);
    let src = src_owned.as_str();
    let mut out: Vec<String> = Vec::new();
    let mut declared: HashSet<String> = HashSet::new();
    let mut in_import = false;
    let mut main_depth: i32 = -1;
    let mut switch_depth: i32 = -1;
    let mut arm_open = false;
    let mut in_struct = false;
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
        for u in ["go ", "defer ", "select", "chan "] {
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
        // 💡 type X struct { ... } → class X { let field }
        if let Some(m) = go_struct_re().captures(&s) {
            in_struct = true;
            out.push(format!("{}class {} {{", indent, cap(&m, 1)));
            continue;
        }
        if in_struct {
            if s == "}" {
                in_struct = false;
                out.push(format!("{}}}", indent));
                continue;
            }
            if let Some(first) = s.split_whitespace().next() {
                out.push(format!("{}let {}", indent, first));
            }
            continue;
        }
        // 💡 メソッド func (p Point) M(...) → class Point { fn M(...) }
        if let Some(m) = go_method_re().captures(&s) {
            let mut params: Vec<String> = Vec::new();
            let params_src = cap(&m, 3);
            if !params_src.trim().is_empty() {
                for pp in params_src.split(',') {
                    if let Some(first) = pp.trim().split_whitespace().next() {
                        params.push(first.to_string());
                    }
                }
            }
            out.push(format!("{}class {} {{", indent, cap(&m, 1)));
            out.push(format!(
                "{}fn {}({}) {{",
                indent,
                cap(&m, 2),
                params.join(", ")
            ));
            // 💡 メソッド終了で class も閉じる印として depth を使う代わりに
            // 💡 次の } 行で二重に閉じるため、ここでは開いたままにする
            continue;
        }
        // 💡 switch/case/default
        if let Some(m) = go_switch_re().captures(&s) {
            switch_depth = 0;
            out.push(format!("{}switch {} {{", indent, cap(&m, 1)));
            continue;
        }
        if switch_depth >= 0 {
            if let Some(m) = go_case_re().captures(&s) {
                if arm_open {
                    out.push(format!("{}}}", indent));
                }
                arm_open = true;
                out.push(format!("{}case {} {{", indent, cap(&m, 1)));
                continue;
            }
            if s == "default:" {
                if arm_open {
                    out.push(format!("{}}}", indent));
                }
                arm_open = true;
                out.push(format!("{}default {{", indent));
                continue;
            }
            if s == "}" && switch_depth == 0 {
                if arm_open {
                    out.push(format!("{}}}", indent));
                    arm_open = false;
                }
                switch_depth = -1;
                out.push(format!("{}}}", indent));
                continue;
            }
            switch_depth += s.matches('{').count() as i32 - s.matches('}').count() as i32;
        }
        // 💡 関数リテラル代入 f := func(x int) int { → fn f(x) {
        if let Some(m) = go_funclit_re().captures(&s) {
            let mut params: Vec<String> = Vec::new();
            let params_src = cap(&m, 2);
            if !params_src.trim().is_empty() {
                for pp in params_src.split(',') {
                    if let Some(first) = pp.trim().split_whitespace().next() {
                        params.push(first.to_string());
                    }
                }
            }
            declared.insert(cap(&m, 1));
            out.push(format!(
                "{}fn {}({}) {{",
                indent,
                cap(&m, 1),
                params.join(", ")
            ));
            continue;
        }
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

// 💡 go_prescan_generated は生成Goコードのヘルパー除去と try 形への並べ替えを行う
fn go_prescan_generated(src: &str) -> String {
    let lines: Vec<&str> = src.split('\n').collect();
    let trimmed: Vec<&str> = lines.iter().map(|l| l.trim()).collect();
    let mut skip: HashSet<usize> = HashSet::new();
    let mut rewrite: std::collections::HashMap<usize, String> = std::collections::HashMap::new();
    let block_end = |start: usize| -> usize {
        let mut depth: i64 = 0;
        let mut started = false;
        for i in start..lines.len() {
            let d = lines[i].matches('{').count() as i64 - lines[i].matches('}').count() as i64;
            if d > 0 {
                started = true;
            }
            depth += d;
            if started && depth <= 0 {
                return i;
            }
        }
        lines.len() - 1
    };
    // 💡 uniCallMethod のディスパッチ表（case "Box.get":）を読む
    let mut dispatch: std::collections::HashMap<String, String> = std::collections::HashMap::new();
    let case_re = Regex::new(r#"^case\s+"(\w+)\.(\w+)":"#).unwrap();
    for t in &trimmed {
        if let Some(m) = case_re.captures(t) {
            dispatch.insert(cap(&m, 2), format!("{}_{}", cap(&m, 1), cap(&m, 2)));
        }
    }
    let uni_fn_re = Regex::new(r"^func\s+(uni\w+)\s*\(").unwrap();
    let catch_var_re = Regex::new(r"^var\s+(\w+)\s+any\s*=\s*_r").unwrap();
    for (i, t) in trimmed.iter().enumerate() {
        if uni_fn_re.is_match(t) {
            let end = block_end(i);
            for x in i..=end {
                skip.insert(x);
            }
            continue;
        }
        if *t == "func() {" {
            let end = block_end(i);
            let mut fin: Option<Vec<&str>> = None;
            let mut catch: Option<Vec<String>> = None;
            let mut catch_var = "_e".to_string();
            let mut j = i + 1;
            let mut ok = false;
            while j < end && trimmed[j].starts_with("defer func() {") {
                let dend = block_end(j);
                let seg = &lines[j + 1..dend];
                if seg.join("\n").contains("recover()") {
                    let mut c: Vec<String> = Vec::new();
                    for l in seg {
                        let lt = l.trim();
                        if let Some(m) = catch_var_re.captures(lt) {
                            catch_var = cap(&m, 1);
                            continue;
                        }
                        if lt.starts_with("if _r :=") || lt == "}" {
                            continue;
                        }
                        c.push(l.to_string());
                    }
                    catch = Some(c);
                } else {
                    fin = Some(seg.to_vec());
                }
                j = dend + 1;
                ok = true;
            }
            if ok {
                let body = &lines[j..end];
                let mut out: Vec<String> = vec!["try {".to_string()];
                out.extend(body.iter().map(|l| l.to_string()));
                if let Some(catch) = catch.filter(|c| !c.is_empty()) {
                    out.push(format!("}} catch {} {{", catch_var));
                    out.extend(catch);
                }
                if let Some(fin) = fin {
                    out.push("} finally {".to_string());
                    out.extend(fin.iter().map(|l| l.to_string()));
                }
                out.push("}".to_string());
                rewrite.insert(i, out.join("\n"));
                for x in i + 1..=end {
                    skip.insert(x);
                }
            }
        }
    }
    // 💡 生成ヘルパー呼び出しの書き戻し（行単位・単純形）
    let res: Vec<(Regex, &str)> = vec![
        (
            Regex::new(r#"uniCheckType\(([^,()]+(?:\([^)]*\))?),\s*"[^"]*",\s*"[^"]*"\)"#).unwrap(),
            "$1",
        ),
        (Regex::new(r"uniTruthy\(([^()]*(?:\([^()]*\))?[^()]*)\)").unwrap(), "$1"),
        (
            Regex::new(r"uniEq\(([^,()]+),\s*([^()]*)\)").unwrap(),
            "($1 == $2)",
        ),
        (
            Regex::new(r#"uniSetIndex\((\w+),\s*("[^"]*"),\s*([^()]*)\)"#).unwrap(),
            "$1[$2] = $3",
        ),
        (
            Regex::new(r#"uniIndex\((\w+),\s*("[^"]*")\)"#).unwrap(),
            "$1[$2]",
        ),
        (Regex::new(r"\.\([A-Z]\)").unwrap(), ""),
        (
            Regex::new(r"\.\((?:map\[string\]any|float64|string|bool|\[\]any)\)").unwrap(),
            "",
        ),
        (Regex::new(r"(?m)^(\s*)panic\((.*)\)$").unwrap(), "${1}throw $2"),
    ];
    let mut out: Vec<String> = Vec::new();
    for (i, l) in lines.iter().enumerate() {
        if skip.contains(&i) {
            continue;
        }
        let mut l = rewrite.get(&i).cloned().unwrap_or_else(|| l.to_string());
        loop {
            let prev = l.clone();
            // 💡 uniCallMethod はディスパッチ表で直接関数呼び出しへ戻す
            let call_re = Regex::new(r#"uniCallMethod\((\w+),\s*"(\w+)"\)"#).unwrap();
            l = call_re
                .replace_all(&l, |caps: &Captures<'_>| {
                    let obj = cap(caps, 1);
                    let method = cap(caps, 2);
                    match dispatch.get(&method) {
                        Some(fn_name) => format!("{}({})", fn_name, obj),
                        None => format!("{}.{}()", obj, method),
                    }
                })
                .into_owned();
            for (idx, (re, repl)) in res.iter().enumerate() {
                l = re.replace_all(&l, *repl).into_owned();
                if idx == 2 {
                    l = l.replace("uniPrint(", "print(");
                }
            }
            if l == prev {
                break;
            }
        }
        out.push(l);
    }
    out.join("\n")
}
