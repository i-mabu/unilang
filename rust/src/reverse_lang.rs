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

// 💡 正規表現キャッシュ
fn re_cached(pat: &str) -> Regex {
    thread_local! { static CACHE: std::cell::RefCell<std::collections::HashMap<String,Regex>> = std::cell::RefCell::new(std::collections::HashMap::new()); }
    CACHE.with(|c| {
        let mut c = c.borrow_mut();
        if let Some(r) = c.get(pat) {
            return r.clone();
        }
        let r = Regex::new(pat).unwrap();
        c.insert(pat.to_string(), r.clone());
        r
    })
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

// 💡 split_top は最上位カンマで分割する
fn split_top(s: &str) -> Vec<String> {
    let mut parts = Vec::new();
    let mut depth = 0i32;
    let mut cur = String::new();
    let mut quote: Option<char> = None;
    let mut chars = s.chars().peekable();
    while let Some(c) = chars.next() {
        if let Some(q) = quote {
            cur.push(c);
            if c == '\\' {
                if let Some(n) = chars.next() {
                    cur.push(n);
                }
            } else if c == q {
                quote = None;
            }
            continue;
        }
        match c {
            '"' | '\'' | '`' => {
                quote = Some(c);
                cur.push(c);
            }
            '(' | '[' | '{' => {
                depth += 1;
                cur.push(c);
            }
            ')' | ']' | '}' => {
                depth -= 1;
                cur.push(c);
            }
            ',' if depth == 0 => {
                parts.push(cur);
                cur = String::new();
            }
            _ => cur.push(c),
        }
    }
    parts.push(cur);
    parts
}

// 💡 matching_close は開き括弧に対応する閉じ括弧位置を返す
fn matching_close(s: &str, open: usize) -> Option<usize> {
    let b = s.as_bytes();
    if open >= b.len() {
        return None;
    }
    let (o, c) = match b[open] {
        b'(' => (b'(', b')'),
        b'[' => (b'[', b']'),
        b'{' => (b'{', b'}'),
        _ => return None,
    };
    let mut depth = 0i32;
    let mut i = open;
    while i < b.len() {
        if b[i] == b'"' || b[i] == b'\'' || b[i] == b'`' {
            let q = b[i];
            i += 1;
            while i < b.len() && b[i] != q {
                if b[i] == b'\\' {
                    i += 1;
                }
                i += 1;
            }
            i += 1;
            continue;
        }
        if b[i] == o {
            depth += 1;
        } else if b[i] == c {
            depth -= 1;
            if depth == 0 {
                return Some(i);
            }
        }
        i += 1;
    }
    None
}
fn is_ident_start_byte(b: u8) -> bool {
    b == b'_' || b.is_ascii_alphabetic() || b >= 0x80
}
fn quote_go_str(s: &str) -> String {
    let mut out = String::from("\"");
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\x{:02x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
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
        s = format!(
            "{}({} + {}){}",
            &s[..idx],
            args[0],
            args[1],
            &s[close + 1..]
        );
    }
}

// 💡 rename_uni_calls は生成ヘルパー呼び出し名を UniLang 組み込み名へ戻す
fn rename_uni_calls(s: &str, pairs: &[(&str, &str)]) -> String {
    let mut s = s.to_string();
    for (from, to) in pairs {
        if !s.contains(from) {
            continue;
        }
        let re = re_cached(&format!(r"\b{}\(", from));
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
    static_re!(py_uni_def_re, r"^def uni_(?:str|print|len|add)\(");
    let def_re = py_uni_def_re();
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
        if line.contains("uni_") {
            let line = rewrite_uni_add(line, "uni_add");
            let line = rename_uni_calls(
                &line,
                &[
                    ("uni_print", "print"),
                    ("uni_str", "str"),
                    ("uni_len", "len"),
                ],
            );
            out.push(line);
        } else {
            out.push(line.to_string());
        }
    }
    out.join("\n")
}

// 💡 strip_js_uni_helpers は生成 JavaScript の uni* ヘルパー定義を取り除き、
// 💡 呼び出しを print/str/len/+ へ戻す（生成コード検出時のみ）
fn strip_js_uni_helpers(src: &str) -> String {
    if !src.contains("function uniStr(") {
        return src.to_string();
    }
    static_re!(js_uni_def_re, r"^function uni(?:Str|Print|Len|Add)\(");
    let def_re = js_uni_def_re();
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
        if line.contains("uni") {
            let line = rewrite_uni_add(line, "uniAdd");
            let line = rename_uni_calls(
                &line,
                &[("uniPrint", "print"), ("uniStr", "str"), ("uniLen", "len")],
            );
            out.push(line);
        } else {
            out.push(line.to_string());
        }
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
static_re!(py_self_re, r"\bself\b");
static_re!(py_super_init_re, r"\bsuper\(\)\.__init__\(");
static_re!(py_super_re, r"\bsuper\(\)\.");
static_re!(py_def_re, r"^(async\s+)?def\s+(\w+)\s*\(([^)]*)\)\s*:$");
static_re!(py_class_re, r"^class\s+(\w+)(?:\((\w+)\))?\s*:$");
static_re!(py_if_re, r"^if\s+(.+):$");
static_re!(py_elif_re, r"^elif\s+(.+):$");
static_re!(py_while_re, r"^while\s+(.+):$");
static_re!(py_for_re, r"^for\s+(\w+)\s+in\s+(.+):$");
static_re!(
    py_except_re,
    r"^except(?:\s+[\w.]+)?(?:\s+as\s+(\w+))?\s*:$"
);
static_re!(
    py_assign_re,
    r#"^([A-Za-z_][\w.\[\]"']*)\s*(\+|-|\*|/)?=\s*([^=].*)$"#
);
static_re!(word_only_re, r"^\w+$");
static_re!(py_uni_str_re, r"\buni_str\(");
static_re!(static_assign_re, r"^([A-Z]\w*)\.(\w+) = (.+)$");
static_re!(py_push_re, r"^(.+?)\s*\+\s*\[(.*)\]$");

fn python_to_uni(src: &str) -> Result<String, String> {
    let stripped = strip_python_uni_helpers(src);
    let src = stripped.as_str();
    // 💡 生成コードの asyncio 外枠を外す
    let src_owned: String = {
        let mut kept: Vec<String> = Vec::new();
        let mut in_main = false;
        for l in src.split('\n') {
            let t = l.trim();
            if t == "import asyncio" || t == "asyncio.run(__uni_main())" {
                continue;
            }
            if t == "async def __uni_main():" {
                in_main = true;
                continue;
            }
            if in_main {
                if let Some(rest) = l.strip_prefix("    ") {
                    kept.push(rest.to_string());
                    continue;
                }
                if t.is_empty() {
                    kept.push(l.to_string());
                    continue;
                }
                in_main = false;
            }
            kept.push(l.to_string());
        }
        kept.join("\n")
    };
    let src = src_owned.as_str();
    let unsupported = ["yield", "with ", "global ", "nonlocal ", "assert ", "del "];
    let mut pending_static = false;
    let mut comp_seq = 0usize;
    let mut py_static_fields: std::collections::HashMap<String, Vec<String>> =
        std::collections::HashMap::new();
    let mut declared: HashSet<String> = HashSet::new();
    let mut stack: Vec<(usize, usize, String, String, usize)> = Vec::new();
    let mut py_null_fields: HashSet<String> = HashSet::new();
    let mut py_inserted: std::collections::HashMap<usize, usize> = std::collections::HashMap::new();
    let mut out: Vec<String> = Vec::new();
    let mut skip_indent: i64 = -1;
    for (idx, raw) in src.split('\n').enumerate() {
        let line_no = idx + 1;
        let trimmed_right = raw.trim_end_matches([' ', '\t', '\r']);
        let content = trimmed_right.trim();
        if content.is_empty() || content.starts_with('#') {
            continue;
        }
        let indent0 = (trimmed_right.len() - trimmed_right.trim_start_matches(' ').len()) as i64;
        if skip_indent >= 0 {
            if indent0 > skip_indent {
                continue;
            }
            skip_indent = -1;
        }
        if let Some(m) = py_def_re().captures(content) {
            if matches!(
                cap(&m, 2).as_str(),
                "uni_str"
                    | "uniCheckType"
                    | "uni_type_parts"
                    | "uni_actual_type"
                    | "uni_type_name_compatible"
                    | "uni_await"
            ) {
                skip_indent = indent0;
                continue;
            }
        }
        if content.starts_with("class UniTask") {
            skip_indent = indent0;
            continue;
        }
        for u in unsupported {
            if content.starts_with(u) {
                return Err(format!(
                    "python逆変換: {}行目: \"{}\" は未対応です（UniLangに対応する機構がありません）",
                    line_no,
                    u.trim()
                ));
            }
        }
        if content.starts_with('@') {
            match content {
                "@staticmethod" | "@classmethod" => { pending_static = true; continue; }
                _ => return Err(format!("python逆変換: {}行目: デコレータ {} は未対応です（staticmethod/classmethod のみ対応）", line_no, content)),
            }
        }
        if content.starts_with("import ") || content.starts_with("from ") {
            check_python_import(content, line_no)?;
            continue;
        }
        if re_cached(r#"(?:^|[\s(=,])f['"][^'"]*\{[^{}]*[:!][^{}]*\}"#).is_match(content) {
            return Err(format!(
                "python逆変換: {}行目: 書式指定付き f文字列は未対応です",
                line_no
            ));
        }
        let mut indent = trimmed_right.len() - trimmed_right.trim_start_matches(' ').len();
        let leading_len = trimmed_right.len() - trimmed_right.trim_start_matches([' ', '\t']).len();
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
            while let Some(&(_, parent, _, _, _)) = stack.last() {
                if parent <= indent {
                    break;
                }
                stack.pop();
                out.push(format!("{}}}", " ".repeat(indent)));
            }
            if let Some(&(_, parent, _, _, _)) = stack.last() {
                if parent == indent {
                    stack.pop();
                    out.push(format!("{}}}", " ".repeat(indent)));
                }
            }
        } else {
            // 💡 ブロックを閉じる
            while let Some(&(top, _, _, _, _)) = stack.last() {
                if indent >= top {
                    break;
                }
                stack.pop();
                out.push(format!("{}}}", " ".repeat(indent)));
            }
        }
        if let Some(lines2) = expand_python_comprehension(content, &mut declared, &mut comp_seq)
            .map_err(|e| format!("python逆変換: {}行目: {}", line_no, e))?
        {
            for l in lines2 {
                out.push(format!("{}{}", " ".repeat(indent), l));
            }
            pending_static = false;
            continue;
        }
        let (mut conv, opens) = python_line(content, &mut declared, line_no)?;
        if pending_static && conv.starts_with("fn ") {
            conv = format!("static {}", conv);
        }
        pending_static = false;
        if let Some((_, parent, kind, name, _)) = stack.last().cloned() {
            if kind == "class" && indent == parent + 4 && conv.starts_with("let ") {
                conv = format!("static {}", conv);
                if let Some(m) = re_cached(r"^static let\s+(\w+)").captures(&conv) {
                    py_static_fields.entry(name).or_default().push(cap(&m, 1));
                }
            }
        }
        {
            let m = re_cached(r"^this\.(\w+) = null$").captures(&conv);
            if let Some(m) = m {
                let field = cap(&m, 1);
                for fi in (0..stack.len()).rev() {
                    if stack[fi].2 == "def" && stack[fi].3 != "init" {
                        break;
                    }
                    if stack[fi].2 == "class" {
                        let key = format!("{}.{}", stack[fi].3, field);
                        if !py_null_fields.contains(&key) {
                            py_null_fields.insert(key);
                            let out_idx = stack[fi].4;
                            let cnt = *py_inserted.get(&out_idx).unwrap_or(&0);
                            py_inserted.insert(out_idx, cnt + 1);
                            let pos = out_idx + 1 + cnt;
                            let line = format!("{}let {}", " ".repeat(stack[fi].1 + 4), field);
                            out.insert(pos, line);
                        }
                        conv = String::new();
                        break;
                    }
                }
            }
        }
        if !conv.is_empty() {
            out.push(format!("{}{}", " ".repeat(indent), conv));
        }
        if opens {
            let (kind, class_name) = if conv.starts_with("class ") {
                let n = re_cached(r"^class\s+(\w+)")
                    .captures(&conv)
                    .map(|m| cap(&m, 1))
                    .unwrap_or_default();
                ("class".to_string(), n)
            } else if let Some(m) = re_cached(r"^(?:static\s+|async\s+)*fn\s+(\w+)").captures(&conv)
            {
                ("def".to_string(), cap(&m, 1))
            } else {
                (String::new(), String::new())
            };
            let out_idx = out.len().saturating_sub(1);
            stack.push((indent + 4, indent, kind, class_name, out_idx));
        }
    }
    while stack.pop().is_some() {
        out.push("}".to_string());
    }
    for (cls, fields) in &py_static_fields {
        for field in fields {
            let re = re_cached(&format!(r"\bthis\.{}\b", field));
            for line in out.iter_mut() {
                *line = replace_outside_strings(line, &re, &format!("{}.{}", cls, field));
            }
        }
    }
    // 💡 クラス外の静的フィールド代入をグローバル変数へ寄せる
    let mut statics: Vec<(String, String)> = Vec::new();
    for line in out.iter_mut() {
        if let Some(m) = static_assign_re().captures(line) {
            statics.push((cap(&m, 1), cap(&m, 2)));
            *line = format!("let {}_{} = {}", cap(&m, 1), cap(&m, 2), cap(&m, 3));
        }
    }
    for (cls, field) in &statics {
        let re = re_cached(&format!(r"\b{}\.{}\b", cls, field));
        for line in out.iter_mut() {
            *line = replace_outside_strings(line, &re, &format!("{}_{}", cls, field));
        }
    }
    Ok(out.join("\n") + "\n")
}

fn check_python_import(content: &str, line_no: usize) -> Result<(), String> {
    if content.starts_with("from typing import")
        || content.starts_with("import typing")
        || content.starts_with("from __future__ import")
    {
        return Ok(());
    }
    Err(format!("python逆変換: {}行目: {} は未対応です（UniLangにモジュール機構がなく、対応する組み込みもありません）", line_no, content))
}
fn expand_python_comprehension(
    content: &str,
    declared: &mut HashSet<String>,
    seq: &mut usize,
) -> Result<Option<Vec<String>>, String> {
    let (mut target, rhs, prefix) =
        if let Some(m) = re_cached(r"^(\w+)\s*=\s*(.+)$").captures(content) {
            (cap(&m, 1), cap(&m, 2).trim().to_string(), String::new())
        } else if let Some(r) = content.strip_prefix("return ") {
            (String::new(), r.trim().to_string(), "return ".to_string())
        } else if let Some(m) = re_cached(r"^print\((.+)\)$").captures(content) {
            (
                String::new(),
                cap(&m, 1).trim().to_string(),
                "print".to_string(),
            )
        } else {
            return Ok(None);
        };
    let (inner, kind) = if rhs.starts_with("sum(") && rhs.ends_with(')') {
        (rhs[4..rhs.len() - 1].trim().to_string(), "sum")
    } else if rhs.starts_with('[') && rhs.ends_with(']') {
        (rhs[1..rhs.len() - 1].trim().to_string(), "list")
    } else if rhs.starts_with('{') && rhs.ends_with('}') {
        (rhs[1..rhs.len() - 1].trim().to_string(), "dict")
    } else {
        return Ok(None);
    };
    let b = inner.as_bytes();
    let mut for_idx: Option<usize> = None;
    let mut depth = 0i32;
    let mut i = 0;
    while i + 5 <= inner.len() {
        if b[i] == b'"' || b[i] == b'\'' {
            let q = b[i];
            i += 1;
            while i < inner.len() && b[i] != q {
                i += 1;
            }
            i += 1;
            continue;
        }
        match b[i] {
            b'(' | b'[' | b'{' => depth += 1,
            b')' | b']' | b'}' => depth -= 1,
            _ => {
                if depth == 0 && inner[i..].starts_with(" for ") {
                    for_idx = Some(i);
                    break;
                }
            }
        }
        i += 1;
    }
    let Some(for_idx) = for_idx else {
        return Ok(None);
    };
    let elem = inner[..for_idx].trim().to_string();
    let rest = inner[for_idx + 5..].trim().to_string();
    let Some(m) = re_cached(r"^(\w+)\s+in\s+(.+)$").captures(&rest) else {
        return Err(format!("内包表記の形式が未対応です: {}", content));
    };
    let var = cap(&m, 1);
    let iter_cond = cap(&m, 2).trim().to_string();
    let (mut iter, mut cond) = (iter_cond.clone(), String::new());
    {
        let b = iter_cond.as_bytes();
        let mut depth = 0i32;
        let mut i = 0;
        while i + 4 <= iter_cond.len() {
            if b[i] == b'"' || b[i] == b'\'' {
                let q = b[i];
                i += 1;
                while i < iter_cond.len() && b[i] != q {
                    i += 1;
                }
                i += 1;
                continue;
            }
            match b[i] {
                b'(' | b'[' | b'{' => depth += 1,
                b')' | b']' | b'}' => depth -= 1,
                _ => {
                    if depth == 0 && iter_cond[i..].starts_with(" if ") {
                        iter = iter_cond[..i].trim().to_string();
                        cond = iter_cond[i + 4..].trim().to_string();
                        break;
                    }
                }
            }
            i += 1;
        }
    }
    if iter.contains(" for ") || cond.contains(" for ") {
        return Err(format!("多重の内包表記は未対応です: {}", content));
    }
    *seq += 1;
    let tmp = if !prefix.is_empty() {
        format!("__comp{}", seq)
    } else {
        target.clone()
    };
    declared.insert(var.clone());
    let mut lines = Vec::new();
    let init = match kind {
        "list" => "[]",
        "dict" => "{}",
        _ => "0",
    };
    if !target.is_empty() && declared.contains(&target) {
        lines.push(format!("{} = {}", tmp, init));
    } else {
        lines.push(format!("let {} = {}", tmp, init));
        declared.insert(tmp.clone());
    }
    lines.push(format!("for {} in {} {{", var, python_expr(&iter)));
    let mut body_indent = "    ".to_string();
    if !cond.is_empty() {
        lines.push(format!("{}if {} {{", body_indent, python_expr(&cond)));
        body_indent = "        ".to_string();
    }
    match kind {
        "list" => lines.push(format!(
            "{}{} = push({}, {})",
            body_indent,
            tmp,
            tmp,
            python_expr(&elem)
        )),
        "dict" => {
            let kv: Vec<&str> = elem.splitn(2, ':').collect();
            if kv.len() != 2 {
                return Err(format!("辞書内包表記の形式が未対応です: {}", content));
            }
            lines.push(format!(
                "{}{}[{}] = {}",
                body_indent,
                tmp,
                python_expr(kv[0].trim()),
                python_expr(kv[1].trim())
            ));
        }
        _ => lines.push(format!(
            "{}{} = {} + {}",
            body_indent,
            tmp,
            tmp,
            python_expr(&elem)
        )),
    }
    if !cond.is_empty() {
        lines.push("    }".to_string());
    }
    lines.push("}".to_string());
    if prefix == "return " {
        lines.push(format!("return {}", tmp));
    } else if prefix == "print" {
        lines.push(format!("print({})", tmp));
    }
    let _ = &mut target;
    Ok(Some(lines))
}
fn convert_python_fstrings(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = String::new();
    let mut i = 0;
    while i < s.len() {
        if (b[i] == b'f' || b[i] == b'F')
            && i + 1 < s.len()
            && (b[i + 1] == b'\'' || b[i + 1] == b'"')
            && (i == 0 || !(is_ident_start_byte(b[i - 1]) || b[i - 1].is_ascii_digit()))
        {
            let quote = b[i + 1];
            let mut j = i + 2;
            let mut parts: Vec<String> = Vec::new();
            let mut lit_start = j;
            let mut ok = true;
            while j < s.len() && b[j] != quote {
                if b[j] == b'\\' {
                    j += 2;
                    continue;
                }
                if b[j] == b'{' {
                    if j + 1 < s.len() && b[j + 1] == b'{' {
                        j += 2;
                        continue;
                    }
                    if j > lit_start {
                        let lit = s[lit_start..j].replace("{{", "{").replace("}}", "}");
                        parts.push(quote_go_str(&lit));
                    }
                    let Some(end) = matching_close(s, j) else {
                        ok = false;
                        break;
                    };
                    parts.push(format!("str({})", python_expr(&s[j + 1..end])));
                    j = end + 1;
                    lit_start = j;
                    continue;
                }
                if b[j] == b'}' && j + 1 < s.len() && b[j + 1] == b'}' {
                    j += 2;
                    continue;
                }
                j += 1;
            }
            if !ok || j >= s.len() {
                out.push_str(&s[i..]);
                return out;
            }
            if j > lit_start {
                let lit = s[lit_start..j].replace("{{", "{").replace("}}", "}");
                parts.push(quote_go_str(&lit));
            }
            if parts.is_empty() {
                out.push_str(&quote_go_str(""));
            } else if parts.len() == 1 {
                out.push_str(&parts[0]);
            } else {
                out.push_str(&format!("({})", parts.join(" + ")));
            }
            i = j + 1;
            continue;
        }
        if b[i] == b'"' || b[i] == b'\'' {
            let q = b[i];
            let mut j = i + 1;
            while j < s.len() && b[j] != q {
                if b[j] == b'\\' {
                    j += 1;
                }
                j += 1;
            }
            if j < s.len() {
                j += 1;
            }
            out.push_str(&s[i..j]);
            i = j;
            continue;
        }
        let l = s[i..].chars().next().map(|c| c.len_utf8()).unwrap_or(1);
        out.push_str(&s[i..i + l]);
        i += l;
    }
    out
}

// 💡 python_push_expr は fs + [x] 形式を push(fs, x) へ戻す
fn python_push_expr(s: &str) -> String {
    let mut t = s.trim().to_string();
    if t.starts_with('(') && t.ends_with(')') && t.len() >= 2 {
        t = t[1..t.len() - 1].trim().to_string();
    }
    if let Some(m) = py_push_re().captures(&t) {
        if !cap(&m, 2).trim().is_empty() {
            let mut res = cap(&m, 1).trim().to_string();
            for e in split_top(&cap(&m, 2)) {
                if !e.trim().is_empty() {
                    res = format!("push({}, {})", res, python_expr(e.trim()));
                }
            }
            return res;
        }
    }
    s.to_string()
}

fn python_expr(s: &str) -> String {
    let s = convert_python_fstrings(s);
    let mut s = python_push_expr(&s);
    while let Some(idx) = s.find("list(range(") {
        let open = idx + 4;
        let Some(end) = matching_close(&s, open) else {
            break;
        };
        s = format!("{}{}{}", &s[..idx], &s[open + 1..end], &s[end + 1..]);
    }
    let s = replace_outside_strings(&s, &re_cached(r"\basyncio\.run\("), "await (");
    let s = replace_outside_strings(&s, py_true_re(), "true");
    let s = replace_outside_strings(&s, py_false_re(), "false");
    let s = replace_outside_strings(&s, py_none_re(), "null");
    let s = replace_outside_strings(&s, py_and_re(), "&&");
    let s = replace_outside_strings(&s, py_or_re(), "||");
    let s = replace_outside_strings(&s, py_not_re(), "!");
    let s = replace_outside_strings(&s, py_self_re(), "this");
    let s = replace_outside_strings(&s, py_super_init_re(), "super.init(");
    let s = replace_outside_strings(&s, py_super_re(), "super.");
    replace_outside_strings(&s, py_uni_str_re(), "str(")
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
        return Ok((format!("else {{ if {} {{", python_expr(&cap(&m, 1))), true));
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
        let vals: Vec<String> = pat.split('|').map(|v| python_expr(v.trim())).collect();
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
    r"^for\s*\(\s*(?:let|const|var)\s+(\w+)\s+of\s+(.+)\)\s*\{(.*)$"
);
static_re!(js_catch_re, r"catch\s*\(\s*(\w+)\s*\)");

static_re!(
    js_arrow_re,
    r"^(?:let|const|var)\s+(\w+)\s*=\s*(?:async\s*)?\(([^)]*)\)\s*=>\s*(.+)$"
);
static_re!(js_switch_re, r"^switch\s*\((.+)\)\s*\{$");
static_re!(js_case_re, r"^case\s+(.+):$");
static_re!(
    js_helper_fn_re,
    r"^(?:async\s+)?function\s+(uni_str|uniCheckType|uniTypeParts|uniActualType|uniTypeNameCompatible)\s*\("
);
static_re!(
    js_spread_push_re,
    r"^(.+?)\s*=\s*\(\[\.\.\.\(([^()]+)\),\s*(.+)\]\);?$"
);
static_re!(js_uni_str_re, r"\buni_str\(");
static_re!(js_len_paren_re, r"\((\w+)\)\.length\b");
static_re!(js_len_re, r"(\w+)\.length\b");

fn convert_js_math_trunc(s: &str) -> String {
    let mut s = s.to_string();
    for needle in ["Math.trunc(", "Math.floor("] {
        while let Some(idx) = s.find(needle) {
            let open = idx + needle.len() - 1;
            let Some(end) = matching_close(&s, open) else {
                break;
            };
            let mut inner = s[open + 1..end].trim().to_string();
            if inner.starts_with("Number(")
                && inner.ends_with(')')
                && matching_close(&inner, 6) == Some(inner.len() - 1)
            {
                inner = inner[7..inner.len() - 1].to_string();
            }
            s = format!("{}int({}){}", &s[..idx], inner, &s[end + 1..]);
        }
    }
    s
}
fn convert_js_templates(s: &str) -> Result<String, String> {
    let b = s.as_bytes();
    let mut out = String::new();
    let mut i = 0;
    while i < s.len() {
        if b[i] == b'"' || b[i] == b'\'' {
            let q = b[i];
            let mut j = i + 1;
            while j < s.len() && b[j] != q {
                if b[j] == b'\\' {
                    j += 1;
                }
                j += 1;
            }
            if j < s.len() {
                j += 1;
            }
            out.push_str(&s[i..j]);
            i = j;
            continue;
        }
        if b[i] == b'`' {
            let mut j = i + 1;
            let mut parts: Vec<String> = Vec::new();
            let mut lit_start = j;
            while j < s.len() && b[j] != b'`' {
                if b[j] == b'\\' {
                    j += 2;
                    continue;
                }
                if b[j] == b'$' && j + 1 < s.len() && b[j + 1] == b'{' {
                    if j > lit_start {
                        let lit = s[lit_start..j].replace("\\`", "`").replace("\\$", "$");
                        parts.push(quote_go_str(&lit));
                    }
                    let Some(end) = matching_close(s, j + 1) else {
                        return Err(
                            "javascript逆変換: テンプレートリテラルが閉じていません".to_string()
                        );
                    };
                    let inner = convert_js_templates(&s[j + 2..end])?;
                    parts.push(format!("str({})", inner));
                    j = end + 1;
                    lit_start = j;
                    continue;
                }
                j += 1;
            }
            if j >= s.len() {
                return Err("javascript逆変換: テンプレートリテラルが閉じていません".to_string());
            }
            if j > lit_start {
                let lit = s[lit_start..j].replace("\\`", "`").replace("\\$", "$");
                parts.push(quote_go_str(&lit));
            }
            if parts.is_empty() {
                out.push_str(&quote_go_str(""));
            } else if parts.len() == 1 {
                out.push_str(&parts[0]);
            } else {
                out.push_str(&format!("({})", parts.join(" + ")));
            }
            i = j + 1;
            continue;
        }
        let l = s[i..].chars().next().map(|c| c.len_utf8()).unwrap_or(1);
        out.push_str(&s[i..i + l]);
        i += l;
    }
    Ok(out)
}

fn js_to_uni(src: &str) -> Result<String, String> {
    let stripped = strip_js_uni_helpers(src);
    let src = stripped.as_str();
    // 💡 生成コードの async IIFE 外枠を外す
    let src_owned: String = src
        .split('\n')
        .filter(|l| {
            let t = l.trim();
            t != "(async () => {" && t != "})();"
        })
        .collect::<Vec<_>>()
        .join("\n");
    let src_owned = convert_js_templates(&src_owned)?;
    let src = src_owned.as_str();
    let mut out: Vec<String> = Vec::new();
    let mut skip_depth: i32 = -1;
    let mut depth: i32 = 0;
    let mut in_class: i32 = 0;
    let mut switch_depth: i32 = -1;
    let mut arm_open = false;
    let mut arm_has_body = false;
    let mut arm_vals = String::new();
    let mut class_depth: i32 = 0;
    for (idx, raw) in src.split('\n').enumerate() {
        let line_no = idx + 1;
        let content = raw.trim();
        if content.is_empty() || content.starts_with("//") {
            continue;
        }
        if content.starts_with("import ") || content.starts_with("export ") {
            if content.starts_with("import type ") || content.starts_with("export type ") {
                continue;
            }
            return Err(format!(
                "javascript逆変換: {}行目: {} は未対応です（UniLangにモジュール機構がありません）",
                line_no, content
            ));
        }
        if content.contains("require(") {
            return Err(format!("javascript逆変換: {}行目: require は未対応です（UniLangにモジュール機構がありません）: {}", line_no, content));
        }
        if content.starts_with("do {") {
            return Err(format!(
                "javascript逆変換: {}行目: do-while は未対応です",
                line_no
            ));
        }
        let indent = &raw[..raw.len() - raw.trim_start_matches([' ', '\t']).len()];
        if skip_depth >= 0 {
            depth += content.matches('{').count() as i32 - content.matches('}').count() as i32;
            if depth <= skip_depth {
                skip_depth = -1;
            }
            continue;
        }
        if js_helper_fn_re().is_match(content) {
            skip_depth = depth;
            depth += content.matches('{').count() as i32 - content.matches('}').count() as i32;
            if depth <= skip_depth {
                skip_depth = -1;
            }
            continue;
        }
        depth += content.matches('{').count() as i32 - content.matches('}').count() as i32;
        let mut s = content.to_string();
        // 💡 spread push を戻す
        if let Some(m) = js_spread_push_re().captures(&s) {
            s = format!("{} = push({}, {})", cap(&m, 1), cap(&m, 2), cap(&m, 3));
        }
        s = replace_outside_strings(&s, js_console_re(), "print(");
        s = replace_outside_strings(&s, js_uni_str_re(), "str(");
        s = replace_outside_strings(&s, &re_cached(r"\bString\("), "str(");
        s = convert_js_math_trunc(&s);
        s = replace_outside_strings(&s, js_len_paren_re(), "len($1)");
        s = replace_outside_strings(&s, js_len_re(), "len($1)");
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
            let mut iter = cap(&m, 2).trim().to_string();
            if let Some(am) =
                re_cached(r"^Array\.from\(\{length:\s*(.+)\},\s*\(_.*,\s*\w+\)\s*=>\s*\w+\)$")
                    .captures(&iter)
            {
                iter = format!("range({})", cap(&am, 1).trim());
            }
            s = format!("for {} in {} {{{}", cap(&m, 1), iter, cap(&m, 3));
        }
        // 💡 catch (e) → catch e
        s = js_catch_re().replace_all(&s, "catch $1").into_owned();
        // 💡 クラス内フィールド宣言 name = value;
        if in_class > 0 && class_depth == 1 {
            if let Some(m) = re_cached(r"^(static\s+)?(#?\w+)\s*=\s*(.+);$").captures(content) {
                let mut prefix = if cap(&m, 1).is_empty() {
                    "let ".to_string()
                } else {
                    "static let ".to_string()
                };
                let mut name = cap(&m, 2);
                if let Some(n) = name.strip_prefix('#') {
                    prefix = format!("private {}", prefix);
                    name = n.to_string();
                }
                let val = cap(&m, 3).trim().to_string();
                if val == "null" || val == "undefined" {
                    if !cap(&m, 1).is_empty() {
                        out.push(format!("{}{}{} = null", indent, prefix, name));
                    } else {
                        out.push(format!("{}{}{}", indent, prefix, name));
                    }
                } else {
                    out.push(format!("{}{}{} = {}", indent, prefix, name, val));
                }
                continue;
            }
            if let Some(m) = re_cached(r"^(static\s+)?(#?\w+);$").captures(content) {
                let mut prefix = if cap(&m, 1).is_empty() {
                    "let ".to_string()
                } else {
                    "static let ".to_string()
                };
                let mut name = cap(&m, 2);
                if let Some(n) = name.strip_prefix('#') {
                    prefix = format!("private {}", prefix);
                    name = n.to_string();
                }
                if !cap(&m, 1).is_empty() {
                    out.push(format!("{}{}{} = null", indent, prefix, name));
                } else {
                    out.push(format!("{}{}{}", indent, prefix, name));
                }
                continue;
            }
        }
        // 💡 クラス内メソッド
        if in_class > 0 {
            let body_re = re_cached(
                r"^(static\s+)?(async\s+)?(?:get\s+|set\s+)?(#?\w+)\s*\(([^)]*)\)\s*\{(.*)\}$",
            );
            let open_re =
                re_cached(r"^(static\s+)?(async\s+)?(?:get\s+|set\s+)?(#?\w+)\s*\(([^)]*)\)\s*\{$");
            if let Some(m) = body_re
                .captures(&s)
                .filter(|m| !cap(m, 5).trim().is_empty())
            {
                let mut name = cap(&m, 3);
                if name == "constructor" {
                    name = "init".to_string();
                }
                let mut prefix = if cap(&m, 2).is_empty() {
                    "fn ".to_string()
                } else {
                    "async fn ".to_string()
                };
                if !cap(&m, 1).is_empty() {
                    prefix = format!("static {}", prefix);
                }
                if let Some(n) = name.clone().strip_prefix('#') {
                    prefix = format!("private {}", prefix);
                    name = n.to_string();
                }
                let body_src = cap(&m, 5);
                let body = body_src
                    .trim()
                    .strip_suffix(';')
                    .unwrap_or(body_src.trim())
                    .trim()
                    .to_string();
                s = format!("{}{}({}) {{ {} }}", prefix, name, cap(&m, 4), body);
            } else if let Some(m) = open_re.captures(&s) {
                let mut name = cap(&m, 3);
                if name == "constructor" {
                    name = "init".to_string();
                }
                let mut prefix = if cap(&m, 2).is_empty() {
                    "fn ".to_string()
                } else {
                    "async fn ".to_string()
                };
                if !cap(&m, 1).is_empty() {
                    prefix = format!("static {}", prefix);
                }
                if let Some(n) = name.clone().strip_prefix('#') {
                    prefix = format!("private {}", prefix);
                    name = n.to_string();
                }
                s = format!("{}{}({}) {{", prefix, name, cap(&m, 4));
            }
        }
        s = replace_outside_strings(&s, &re_cached(r"\bthis\.#(\w+)"), "this.$1");
        // 💡 map/filter 代入をループへ展開する
        if let Some(m)=re_cached(r"^(?:let|const|var)\s+(\w+)\s*=\s*(.+?)\.(map|filter)\s*\(\s*(?:\((\w+)\)|(\w+))\s*=>\s*(.+)\)\s*;?$").captures(content) {
            let param=if !cap(&m,4).is_empty() { cap(&m,4) } else { cap(&m,5) };
            let body_src=cap(&m,6); let body=body_src.trim().strip_suffix(';').unwrap_or(body_src.trim()).to_string();
            let recv=replace_outside_strings(cap(&m,2).trim(), &re_cached(r"\bString\("), "str(");
            out.push(format!("{}let {} = []",indent,cap(&m,1)));
            out.push(format!("{}for {} in {} {{",indent,param,recv));
            if cap(&m,3)=="map" {
                out.push(format!("{}    {} = push({}, {})",indent,cap(&m,1),cap(&m,1),body));
            } else {
                out.push(format!("{}    if {} {{",indent,body));
                out.push(format!("{}        {} = push({}, {})",indent,cap(&m,1),cap(&m,1),param));
                out.push(format!("{}    }}",indent));
            }
            out.push(format!("{}}}",indent));
            continue;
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
            arm_open = false;
            arm_has_body = false;
            s = format!("switch {} {{", cap(&m, 1));
        } else if switch_depth >= 0 {
            if let Some(m) = js_case_re().captures(&s) {
                if arm_open && !arm_has_body && !arm_vals.is_empty() {
                    arm_vals = format!("{}, {}", arm_vals, cap(&m, 1).trim());
                    if let Some(last) = out.last_mut() {
                        *last = format!("{}case {} {{", indent, arm_vals);
                    }
                    continue;
                }
                if arm_open {
                    out.push(format!("{}}}", indent));
                }
                arm_vals = cap(&m, 1).trim().to_string();
                s = format!("case {} {{", arm_vals);
                arm_open = true;
                arm_has_body = false;
            } else if s == "default:" {
                if arm_open {
                    out.push(format!("{}}}", indent));
                }
                arm_vals = String::new();
                s = "default {".to_string();
                arm_open = true;
                arm_has_body = false;
            } else if s == "}" && switch_depth == 0 {
                if arm_open {
                    out.push(format!("{}}}", indent));
                    arm_open = false;
                }
                switch_depth = -1;
            } else if (s == "break;" || s == "break") && switch_depth == 0 && arm_open {
                continue;
            } else {
                if arm_open {
                    arm_has_body = true;
                }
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
    // 💡 クラス外の静的フィールド代入をグローバル変数へ寄せる
    let mut statics: Vec<(String, String)> = Vec::new();
    for line in out.iter_mut() {
        if let Some(m) = static_assign_re().captures(line) {
            statics.push((cap(&m, 1), cap(&m, 2)));
            *line = format!("let {}_{} = {}", cap(&m, 1), cap(&m, 2), cap(&m, 3));
        }
    }
    for (cls, field) in &statics {
        let re = re_cached(&format!(r"\b{}\.{}\b", cls, field));
        for line in out.iter_mut() {
            *line = replace_outside_strings(line, &re, &format!("{}_{}", cls, field));
        }
    }
    Ok(out.join("\n") + "\n")
}

// 📌 Go 部分集合
static_re!(go_main_re, r"^func\s+main\s*\(\s*\)\s*\{$");
static_re!(go_println_re, r"\bfmt\.Println\(");
static_re!(go_nil_re, r"\bnil\b");
static_re!(
    go_func_re,
    r"^(async\s+)?func\s+(\w+)(?:\[[^\]]*\])?\s*\(([^)]*)\)\s*(?:[\w\[\]<>., ]+?\s*)?\{$"
);
static_re!(
    go_for_range_re,
    r"^for\s+(?:_\s*,\s*)?(\w+)\s*:=\s*range\s+([^{]+)\{(.*)$"
);
static_re!(go_for_cond_re, r"^for\s+(.+)\s*\{$");
static_re!(
    go_var_re,
    r"^var\s+(\w+)(?:\s+[\w\[\]<>., ]+?)?\s*=\s*(.+)$"
);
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

static_re!(go_var_noinit_re, r"^var\s+(\w+)(?:\s+[\w\[\]<>., ]+)?$");

// 💡 convert_go_composite_literals は []any{...} / map[string]any{...} を戻す
fn convert_go_composite_literals(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = String::new();
    let mut i = 0usize;
    while i < b.len() {
        if b[i] == b'"' || b[i] == b'\'' || b[i] == b'`' {
            let q = b[i];
            let mut j = i + 1;
            while j < b.len() && b[j] != q {
                if b[j] == b'\\' {
                    j += 1;
                }
                j += 1;
            }
            if j < b.len() {
                j += 1;
            }
            out.push_str(&s[i..j]);
            i = j;
            continue;
        }
        let rest = &s[i..];
        if rest.starts_with("[]any{") || rest.starts_with("map[string]any{") {
            let is_list = rest.starts_with("[]any{");
            let open = i + if is_list {
                "[]any".len()
            } else {
                "map[string]any".len()
            };
            let mut depth = 0i32;
            let mut end: Option<usize> = None;
            let mut j = open;
            while j < b.len() {
                if b[j] == b'"' || b[j] == b'\'' || b[j] == b'`' {
                    let q = b[j];
                    j += 1;
                    while j < b.len() && b[j] != q {
                        if b[j] == b'\\' {
                            j += 1;
                        }
                        j += 1;
                    }
                    j += 1;
                    continue;
                }
                if b[j] == b'{' {
                    depth += 1;
                }
                if b[j] == b'}' {
                    depth -= 1;
                    if depth == 0 {
                        end = Some(j);
                        break;
                    }
                }
                j += 1;
            }
            let Some(end) = end else {
                out.push_str(&s[i..]);
                break;
            };
            let inner = convert_go_composite_literals(&s[open + 1..end]);
            if is_list {
                out.push_str(&format!("[{}]", inner));
            } else {
                out.push_str(&format!("{{{}}}", inner));
            }
            i = end + 1;
            continue;
        }
        // 💡 UTF-8 の1文字分進める
        let ch_len = s[i..].chars().next().map(|c| c.len_utf8()).unwrap_or(1);
        out.push_str(&s[i..i + ch_len]);
        i += ch_len;
    }
    out
}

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
            if let Some(m) = re_cached(r#"^import\s+(?:(\w+)\s+)?"([\w./]+)""#).captures(content) {
                let mut pkg = cap(&m, 1);
                if pkg.is_empty() {
                    pkg = cap(&m, 2).rsplit('/').next().unwrap_or("").to_string();
                }
                if pkg != "fmt" && re_cached(&format!(r"\b{}\.", regex::escape(&pkg))).is_match(src)
                {
                    return Err(format!("go逆変換: {}行目: import {:?} は未対応です（UniLangにモジュール機構がなく、{} に対応する組み込みもありません）", line_no, cap(&m,2), pkg));
                }
            }
            continue;
        }
        for u in ["go ", "defer ", "select", "chan "] {
            if content.starts_with(u) {
                return Err(format!("go逆変換: {}行目: {:?} は未対応です（UniLangに goroutine/channel 相当の並行実行機構がありません）", line_no, u.trim()));
            }
        }
        if content.contains("make(chan") || content.contains("<-") {
            return Err(format!("go逆変換: {}行目: channel は未対応です（UniLangに goroutine/channel 相当の並行実行機構がありません）: {}", line_no, content));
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
                    if let Some(first) = pp.split_whitespace().next() {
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
                    if let Some(first) = pp.split_whitespace().next() {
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
        s = re_cached(r"(?m)^(\s*)panic\((.*)\)$")
            .replace_all(&s, "${1}throw $2")
            .into_owned();
        s = replace_outside_strings(&s, go_println_re(), "print(");
        s = replace_outside_strings(&s, go_nil_re(), "null");
        s = convert_go_composite_literals(&s);
        // 💡 型付き nil 変換と型アサーションは UniLang に対応物がないため外す
        s = replace_outside_strings(&s, &re_cached(r"\bmap\[string\]any\(null\)"), "null");
        s = replace_outside_strings(&s, &re_cached(r"\[\]any\(null\)"), "null");
        s = replace_outside_strings(
            &s,
            &re_cached(r"\.\((?:map\[string\]any|\[\]any|float64|string|bool|int|any)\)"),
            "",
        );
        // 💡 関数宣言（型を落とす）
        if let Some(m) = go_func_re().captures(&s) {
            let mut params: Vec<String> = Vec::new();
            let params_src = cap(&m, 3);
            if !params_src.trim().is_empty() {
                for p in params_src.split(',') {
                    if let Some(first) = p.split_whitespace().next() {
                        declared.insert(first.to_string());
                        params.push(first.to_string());
                    }
                }
            }
            let prefix = if cap(&m, 1).is_empty() {
                "fn "
            } else {
                "async fn "
            };
            s = format!("{}{}({}) {{", prefix, cap(&m, 2), params.join(", "));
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
        // 💡 var 宣言（初期化子なし）
        if !s.contains('=') {
            if let Some(m) = go_var_noinit_re().captures(&s) {
                let name = cap(&m, 1);
                declared.insert(name.clone());
                out.push(format!("{}let {} = null", indent, name));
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

// 💡 GoRevCtx は生成Goコードの逆変換中に保持する文脈
struct GoRevCtx {
    dispatch: std::collections::HashMap<String, String>,
    var_class: std::collections::HashMap<String, String>,
    cur_class: String,
}
// 💡 rewrite_go_helper_calls_ctx は生成Goヘルパー呼び出しを UniLang 式へ戻す
fn rewrite_go_helper_calls_ctx(s: &str, ctx: &GoRevCtx) -> String {
    let ops: std::collections::HashMap<&str, &str> = [
        ("uniAdd", "+"),
        ("uniSub", "-"),
        ("uniMul", "*"),
        ("uniDiv", "/"),
        ("uniMod", "%"),
        ("uniEq", "=="),
        ("uniNe", "!="),
        ("uniLt", "<"),
        ("uniLe", "<="),
        ("uniGt", ">"),
        ("uniGe", ">="),
        ("uniAnd", "&&"),
        ("uniOr", "||"),
    ]
    .into_iter()
    .collect();
    let names = [
        "uniCheckType",
        "uniAwait",
        "uniSetIndex",
        "uniCallMember",
        "uniCallMethod",
        "uniTruthy",
        "uniIndex",
        "uniPrint",
        "uniList",
        "uniRange",
        "uniPush",
        "uniNeg",
        "uniLen",
        "uniStr",
        "uniInt",
        "uniNot",
        "uniAdd",
        "uniSub",
        "uniMul",
        "uniDiv",
        "uniMod",
        "uniEq",
        "uniNe",
        "uniLt",
        "uniLe",
        "uniGt",
        "uniGe",
        "uniAnd",
        "uniOr",
        "append",
    ];
    let b = s.as_bytes();
    let mut out = String::new();
    let mut i = 0usize;
    while i < b.len() {
        if b[i] == b'"' || b[i] == b'\'' || b[i] == b'`' {
            let q = b[i];
            let mut j = i + 1;
            while j < b.len() && b[j] != q {
                if b[j] == b'\\' {
                    j += 1;
                }
                j += 1;
            }
            if j < b.len() {
                j += 1;
            }
            out.push_str(&s[i..j]);
            i = j;
            continue;
        }
        let mut matched = false;
        for name in names {
            if !s[i..].starts_with(&format!("{}(", name)) {
                continue;
            }
            if i > 0 && (b[i - 1] == b'_' || b[i - 1].is_ascii_alphanumeric()) {
                continue;
            }
            let open = i + name.len();
            let mut depth = 0i32;
            let mut end: Option<usize> = None;
            let mut j = open;
            while j < b.len() {
                if b[j] == b'"' || b[j] == b'\'' || b[j] == b'`' {
                    let q = b[j];
                    j += 1;
                    while j < b.len() && b[j] != q {
                        if b[j] == b'\\' {
                            j += 1;
                        }
                        j += 1;
                    }
                    j += 1;
                    continue;
                }
                if b[j] == b'(' || b[j] == b'[' || b[j] == b'{' {
                    depth += 1;
                }
                if b[j] == b')' || b[j] == b']' || b[j] == b'}' {
                    depth -= 1;
                    if depth == 0 {
                        end = Some(j);
                        break;
                    }
                }
                j += 1;
            }
            let Some(end) = end else { continue };
            let inner = &s[open + 1..end];
            let args: Vec<String> = if inner.trim().is_empty() {
                Vec::new()
            } else {
                split_top(inner)
                    .iter()
                    .map(|a| rewrite_go_helper_calls_ctx(a.trim(), ctx))
                    .collect()
            };
            if let Some(op) = ops.get(name) {
                if args.len() == 2 {
                    out.push_str(&format!("({} {} {})", args[0], op, args[1]));
                    i = end + 1;
                    matched = true;
                    break;
                }
            }
            match (name, args.len()) {
                ("uniAwait", 1) => out.push_str(&format!("(await {})", args[0])),
                ("uniCheckType", _) if !args.is_empty() => {
                    let mut stripped = false;
                    if args.len() >= 2 {
                        let want = args[1].trim().trim_matches('"');
                        let base = want.split('<').next().unwrap_or("");
                        if !matches!(
                            base,
                            "" | "unknown"
                                | "any"
                                | "int"
                                | "float"
                                | "string"
                                | "bool"
                                | "null"
                                | "void"
                                | "list"
                                | "dict"
                        ) {
                            for key in ctx.dispatch.keys() {
                                if key.starts_with(&format!("{}.", base)) {
                                    stripped = true;
                                }
                            }
                        }
                    }
                    if stripped {
                        out.push_str(&args[0]);
                    } else {
                        out.push_str(&format!("uniCheckType({})", args.join(", ")));
                    }
                }
                ("uniCallMethod", _) | ("uniCallMember", _) if args.len() >= 2 => {
                    let obj = args[0].trim().to_string();
                    let method = args[1].trim().trim_matches('"').to_string();
                    let mut rest: Vec<String> = args[2..].to_vec();
                    if name == "uniCallMember" && rest.len() == 1 {
                        let mut a = rest[0].trim().to_string();
                        if let Some(x) = a.strip_prefix("[]any") {
                            a = x.to_string();
                        }
                        if (a.starts_with('{') && a.ends_with('}'))
                            || (a.starts_with('[') && a.ends_with(']'))
                        {
                            let inner = a[1..a.len() - 1].trim().to_string();
                            rest = if inner.is_empty() {
                                Vec::new()
                            } else {
                                split_top(&inner)
                                    .iter()
                                    .map(|x| x.trim().to_string())
                                    .collect()
                            };
                        }
                    }
                    let mut fn_name = String::new();
                    if let Some(m) = re_cached(r"^([A-Z]\w*)\s*\(").captures(&obj) {
                        if let Some(f) = ctx.dispatch.get(&format!("{}.{}", cap(&m, 1), method)) {
                            fn_name = f.clone();
                        }
                    }
                    if fn_name.is_empty() {
                        if let Some(cls) = ctx.var_class.get(&obj) {
                            if let Some(f) = ctx.dispatch.get(&format!("{}.{}", cls, method)) {
                                fn_name = f.clone();
                            }
                        }
                    }
                    if fn_name.is_empty()
                        && (obj == "_this" || obj == "this" || obj == "__uniObj")
                        && !ctx.cur_class.is_empty()
                    {
                        if let Some(f) = ctx.dispatch.get(&format!("{}.{}", ctx.cur_class, method))
                        {
                            fn_name = f.clone();
                        }
                    }
                    if fn_name.is_empty() {
                        let cands: Vec<String> = ctx
                            .dispatch
                            .iter()
                            .filter(|(k, _)| k.ends_with(&format!(".{}", method)))
                            .map(|(_, v)| v.clone())
                            .collect();
                        if cands.len() == 1 {
                            fn_name = cands[0].clone();
                        }
                    }
                    if !fn_name.is_empty() {
                        let mut all = vec![obj];
                        all.extend(rest);
                        out.push_str(&format!("{}({})", fn_name, all.join(", ")));
                    } else if obj == "__uniObj" {
                        out.push_str(&format!("{}.{}({})", obj, method, rest.join(", ")));
                    } else {
                        out.push_str(&format!(
                            "uniCallMember({}, {:?}, []any{{{}}})",
                            obj,
                            method,
                            rest.join(", ")
                        ));
                    }
                }
                ("uniNeg", 1) => out.push_str(&format!("(-{})", args[0])),
                ("uniRange", 1) => out.push_str(&format!("range({})", args[0])),
                ("uniPush", 2) => out.push_str(&format!("push({}, {})", args[0], args[1])),
                ("uniTruthy", 1) => out.push_str(&args[0]),
                ("uniNot", 1) => out.push_str(&format!("(!{})", args[0])),
                ("uniIndex", 2) => out.push_str(&format!("{}[{}]", args[0], args[1])),
                ("uniSetIndex", 3) => {
                    out.push_str(&format!("{}[{}] = {}", args[0], args[1], args[2]))
                }
                ("uniLen", 1) => out.push_str(&format!("len({})", args[0])),
                ("uniPrint", _) => out.push_str(&format!("print({})", args.join(", "))),
                ("uniStr", 1) => out.push_str(&format!("str({})", args[0])),
                ("uniInt", 1) => out.push_str(&format!("int({})", args[0])),
                ("uniList", 1) => out.push_str(&args[0]),
                ("append", 2) => out.push_str(&format!("push({}, {})", args[0], args[1])),
                _ => out.push_str(&format!("{}({})", name, args.join(", "))),
            }
            i = end + 1;
            matched = true;
            break;
        }
        if matched {
            continue;
        }
        let ch_len = s[i..].chars().next().map(|c| c.len_utf8()).unwrap_or(1);
        out.push_str(&s[i..i + ch_len]);
        i += ch_len;
    }
    out
}

// 💡 go_prescan_generated は生成Goコードのヘルパー除去と try 形への並べ替えを行う
fn go_prescan_generated(src: &str) -> String {
    let mut cur = src.to_string();
    for _ in 0..4 {
        let next = go_prescan_generated_once(&cur);
        if next == cur {
            break;
        }
        cur = next;
    }
    cur
}

fn go_prescan_generated_once(src: &str) -> String {
    let lines: Vec<&str> = src.split('\n').collect();
    let trimmed: Vec<&str> = lines.iter().map(|l| l.trim()).collect();
    let mut skip: HashSet<usize> = HashSet::new();
    let mut rewrite: std::collections::HashMap<usize, String> = std::collections::HashMap::new();
    let block_end = |start: usize| -> usize {
        let mut depth: i64 = 0;
        let mut started = false;
        for (i, line) in lines.iter().enumerate().skip(start) {
            let d = line.matches('{').count() as i64 - line.matches('}').count() as i64;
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
    let case_re = re_cached(r#"^case\s+"(\w+)\.(\w+)":"#);
    for t in &trimmed {
        if let Some(m) = case_re.captures(t) {
            dispatch.insert(
                format!("{}.{}", cap(&m, 1), cap(&m, 2)),
                format!("{}_{}", cap(&m, 1), cap(&m, 2)),
            );
        }
    }
    let mut var_class: std::collections::HashMap<String, String> = std::collections::HashMap::new();
    let mut decl_null_line: std::collections::HashMap<String, usize> =
        std::collections::HashMap::new();
    for (i, t) in trimmed.iter().enumerate() {
        if let Some(m)=re_cached(r"^(?:var\s+)?(\w+)(?:\s+[\w\[\]<>., ]+?)?\s*(?::=|=)\s*(?:uniCheckType\()?([A-Z]\w*)\s*\(").captures(t) {
            var_class.insert(cap(&m,1),cap(&m,2));
        }
        if !t.contains('=') {
            if let Some(m) = re_cached(r"^var\s+(\w+)(?:\s+[\w\[\]<>., ]+)?$").captures(t) {
                decl_null_line.insert(cap(&m, 1), i);
            }
        }
    }
    {
        let mut depth = 0i32;
        let mut in_main = false;
        let mut main_depth = -1i32;
        let literal = re_cached(r#"^(-?\d+(?:\.\d+)?|"(?:[^"\\]|\\.)*"|true|false|nil)$"#);
        for (i, t) in trimmed.iter().enumerate() {
            if re_cached(r"^func\s+main\s*\(\s*\)\s*\{$").is_match(t) {
                in_main = true;
                main_depth = depth;
            }
            if in_main && depth == main_depth + 1 {
                if let Some(m) = re_cached(r"^(\w+)\s*=\s*(.+)$").captures(t) {
                    if let Some(&decl_idx) = decl_null_line.get(&cap(&m, 1)) {
                        if literal.is_match(cap(&m, 2).trim()) {
                            rewrite.insert(
                                decl_idx,
                                format!("{} = {}", lines[decl_idx].trim(), cap(&m, 2).trim()),
                            );
                            skip.insert(i);
                            decl_null_line.remove(&cap(&m, 1));
                        }
                    }
                }
            }
            depth += t.matches('{').count() as i32 - t.matches('}').count() as i32;
            if in_main && depth <= main_depth {
                in_main = false;
            }
        }
    }
    let uni_fn_re = re_cached(r"^func\s+(uni\w+)\s*\(");
    let catch_var_re = re_cached(r"^var\s+(\w+)\s+any\s*=\s*_r");
    let async_chan_re = re_cached(r"^func\s+(\w+)(\[[^\]]*\])?\s*\((.*)\)\s+chan any\s*\{$");
    for (i, t) in trimmed.iter().enumerate() {
        if skip.contains(&i) {
            continue;
        }
        if let Some(m) = async_chan_re.captures(t) {
            let end = block_end(i);
            if end > i + 4
                && trimmed[i + 1].contains("make(chan any")
                && trimmed[i + 2].starts_with("go func()")
            {
                rewrite.insert(
                    i,
                    format!("async func {}{}({}) {{", cap(&m, 1), cap(&m, 2), cap(&m, 3)),
                );
                skip.insert(i + 1);
                skip.insert(i + 2);
                skip.insert(end - 2);
                skip.insert(end - 1);
                continue;
            }
        }
        if let Some(m) = uni_fn_re.captures(t) {
            if matches!(
                cap(&m, 1).as_str(),
                "uniCallValue"
                    | "uniCallMember"
                    | "uniDisplayValue"
                    | "uniLenValue"
                    | "uniCallValueTyped"
                    | "uniSubstType"
            ) {
                continue;
            }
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
                    let mut dropped_recover = false;
                    for (idx, l) in seg.iter().enumerate() {
                        let lt = l.trim();
                        if let Some(m) = catch_var_re.captures(lt) {
                            if catch_var == "_e" {
                                catch_var = cap(&m, 1);
                                continue;
                            }
                        }
                        if lt.starts_with("if _r :=") && !dropped_recover {
                            dropped_recover = true;
                            continue;
                        }
                        if (lt == "}" && idx == seg.len() - 1) || lt == format!("_ = {}", catch_var)
                        {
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
            re_cached(r"uniTruthy\(([^()]*(?:\([^()]*\))?[^()]*)\)"),
            "$1",
        ),
        (re_cached(r"uniEq\(([^,()]+),\s*([^()]*)\)"), "($1 == $2)"),
        (
            re_cached(r#"uniSetIndex\((\w+),\s*("[^"]*"),\s*([^()]*)\)"#),
            "$1[$2] = $3",
        ),
        (re_cached(r#"uniIndex\((\w+),\s*("[^"]*")\)"#), "$1[$2]"),
        (re_cached(r"\.\([A-Z]\)"), ""),
        (
            re_cached(r"\.\((?:map\[string\]any|float64|string|bool|\[\]any)\)"),
            "",
        ),
        (re_cached(r"(?m)^(\s*)panic\((.*)\)$"), "${1}throw $2"),
    ];
    let call_re = re_cached(r#"uniCallMethod\((\w+),\s*"(\w+)"\)"#);
    let mut out: Vec<String> = Vec::new();
    let mut cur_class = String::new();
    for (i, l) in lines.iter().enumerate() {
        if skip.contains(&i) {
            continue;
        }
        if let Some(m) = re_cached(r"^func\s+(\w+)\s*\(").captures(trimmed[i]) {
            cur_class = String::new();
            let fname = cap(&m, 1);
            if let Some(j) = fname.find('_') {
                if j > 0 && dispatch.contains_key(&format!("{}.{}", &fname[..j], &fname[j + 1..])) {
                    cur_class = fname[..j].to_string();
                }
            }
        }
        let mut l = rewrite.get(&i).cloned().unwrap_or_else(|| l.to_string());
        if !re_cached(r"^func\s+uni\w+\s*\(").is_match(trimmed[i]) {
            l = rewrite_go_helper_calls_ctx(
                &l,
                &GoRevCtx {
                    dispatch: dispatch.clone(),
                    var_class: var_class.clone(),
                    cur_class: cur_class.clone(),
                },
            );
        }
        loop {
            let prev = l.clone();
            // 💡 uniCallMethod はディスパッチ表で直接関数呼び出しへ戻す
            l = call_re
                .replace_all(&l, |caps: &Captures<'_>| {
                    let obj = cap(caps, 1);
                    let method = cap(caps, 2);
                    if let Some(cls) = var_class.get(&obj) {
                        if let Some(fn_name) = dispatch.get(&format!("{}.{}", cls, method)) {
                            return format!("{}({})", fn_name, obj);
                        }
                    }
                    format!("{}.{}()", obj, method)
                })
                .into_owned();
            for (idx, (re, repl)) in res.iter().enumerate() {
                l = re.replace_all(&l, *repl).into_owned();
                if idx == 1 {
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
