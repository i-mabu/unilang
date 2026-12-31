// 📌 YAML/TOML 逆変換（部分集合パーサ）
use crate::formats::{go_parse_float, go_quote, go_unquote, list_items, map_entries, uni_literal};
use crate::interp::{OrderedMap, Value};
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

// 💡 順序保持マップ含む値を UniLang リテラルにする（順序を保つ）
pub fn uni_literal_ordered(v: &Value) -> String {
    match v {
        Value::Map(_) => {
            let parts: Vec<String> = map_entries(v)
                .unwrap()
                .iter()
                .map(|(k, val)| format!("{}: {}", go_quote(k), uni_literal_ordered(val)))
                .collect();
            format!("{{{}}}", parts.join(", "))
        }
        Value::List(_) => {
            let parts: Vec<String> = list_items(v)
                .unwrap()
                .iter()
                .map(uni_literal_ordered)
                .collect();
            format!("[{}]", parts.join(", "))
        }
        _ => uni_literal(v),
    }
}

// 💡 トップレベルのマップを let 文列にする
fn ordered_to_uni(m: &Value) -> String {
    let mut sb = String::new();
    if let Some(entries) = map_entries(m) {
        for (k, v) in &entries {
            sb.push_str(&format!("let {} = {}\n", k, uni_literal_ordered(v)));
        }
    }
    sb
}

// 💡 空の順序保持マップ値を作る
fn new_ordered() -> Value {
    Value::Map(Rc::new(RefCell::new(OrderedMap {
        keys: Vec::new(),
        vals: HashMap::new(),
    })))
}

// 💡 マップへ値を入れる（既存キーは位置を保って上書き）
fn map_set(m: &Value, k: &str, v: Value) {
    if let Value::Map(map) = m {
        let mut map = map.borrow_mut();
        if !map.vals.contains_key(k) {
            map.keys.push(k.to_string());
        }
        map.vals.insert(k.to_string(), v);
    }
}

// 💡 マップから値を引く
fn map_get(m: &Value, k: &str) -> Option<Value> {
    if let Value::Map(map) = m {
        map.borrow().vals.get(k).cloned()
    } else {
        None
    }
}

// 💡 リスト値を作る
fn list_value(items: Vec<Value>) -> Value {
    Value::List(Rc::new(RefCell::new(items)))
}

// 📌 YAML 部分集合パーサ
struct YamlLine {
    indent: usize,
    text: String,
    no: usize,
}

// 💡 YAML ソースを UniLang ソースへ変換する
pub fn parse_yaml(src: &str) -> Result<String, String> {
    let mut lines: Vec<YamlLine> = Vec::new();
    for (i, raw) in src.split('\n').enumerate() {
        let trimmed = raw.trim_end_matches([' ', '\t', '\r']);
        let content = trimmed.trim();
        if content.is_empty() || content.starts_with('#') || content == "---" {
            continue;
        }
        if content.starts_with("...") {
            return Err("YAML逆変換では複数ドキュメントは未対応です".to_string());
        }
        // 💡 インデントは先頭スペース数（タブ検査は Go 版でも無効化されている）
        let indent = trimmed.len() - trimmed.trim_start_matches(' ').len();
        lines.push(YamlLine {
            indent,
            text: content.to_string(),
            no: i + 1,
        });
    }
    if lines.is_empty() {
        return Ok(String::new());
    }
    let mut pos = 0usize;
    let first_indent = lines[0].indent;
    let v = yaml_block(&mut lines, &mut pos, first_indent)?;
    if pos < lines.len() {
        return Err(format!("{}行目: YAMLの構造が不正です", lines[pos].no));
    }
    if matches!(v, Value::Map(_)) {
        return Ok(ordered_to_uni(&v));
    }
    Ok(format!("let data = {}\n", uni_literal_ordered(&v)))
}

// 💡 インデント単位のブロック（リスト・マップ・スカラー）を読む
fn yaml_block(lines: &mut Vec<YamlLine>, pos: &mut usize, indent: usize) -> Result<Value, String> {
    if *pos >= lines.len() {
        return Ok(Value::Null);
    }
    if lines[*pos].text.starts_with("- ") || lines[*pos].text == "-" {
        let mut out: Vec<Value> = Vec::new();
        while *pos < lines.len()
            && lines[*pos].indent == indent
            && (lines[*pos].text.starts_with("- ") || lines[*pos].text == "-")
        {
            let rest = lines[*pos]
                .text
                .strip_prefix('-')
                .unwrap()
                .trim()
                .to_string();
            if rest.is_empty() {
                *pos += 1;
                if *pos < lines.len() && lines[*pos].indent > indent {
                    let next_indent = lines[*pos].indent;
                    let v = yaml_block(lines, pos, next_indent)?;
                    out.push(v);
                } else {
                    out.push(Value::Null);
                }
                continue;
            }
            // 💡 "- key: value" 形式は同一行からマップが始まる
            if yaml_split_key(&rest).is_some() && !rest.starts_with('[') && !rest.starts_with('{') {
                lines[*pos].text = rest;
                lines[*pos].indent = indent + 2;
                let v = yaml_block(lines, pos, indent + 2)?;
                out.push(v);
                continue;
            }
            let v = yaml_scalar(&rest, lines[*pos].no)?;
            out.push(v);
            *pos += 1;
        }
        return Ok(list_value(out));
    }
    if yaml_split_key(&lines[*pos].text).is_some() {
        let m = new_ordered();
        while *pos < lines.len() && lines[*pos].indent == indent {
            let (k, rest) = match yaml_split_key(&lines[*pos].text) {
                Some(pair) => pair,
                None => break,
            };
            let no = lines[*pos].no;
            *pos += 1;
            if !rest.is_empty() {
                let v = yaml_scalar(&rest, no)?;
                map_set(&m, &k, v);
                continue;
            }
            if *pos < lines.len() && lines[*pos].indent > indent {
                let next_indent = lines[*pos].indent;
                let v = yaml_block(lines, pos, next_indent)?;
                map_set(&m, &k, v);
            } else if *pos < lines.len()
                && lines[*pos].indent == indent
                && (lines[*pos].text.starts_with("- ") || lines[*pos].text == "-")
            {
                // 💡 値のリストがキーと同じインデントで続く形
                let v = yaml_block(lines, pos, indent)?;
                map_set(&m, &k, v);
            } else {
                map_set(&m, &k, Value::Null);
            }
        }
        return Ok(m);
    }
    let v = yaml_scalar(&lines[*pos].text.clone(), lines[*pos].no);
    *pos += 1;
    v
}

// 💡 "key: value" / "key:" を分ける
fn yaml_split_key(s: &str) -> Option<(String, String)> {
    if s.starts_with('"') || s.starts_with('\'') {
        let q = s.as_bytes()[0];
        // 💡 閉じ引用符はエスケープを考慮せず最初に現れるもの
        let end = s[1..].bytes().position(|b| b == q)?;
        let rest = s[end + 2..].trim();
        if !rest.starts_with(':') {
            return None;
        }
        let key = if q == b'\'' {
            s[1..end + 1].to_string()
        } else {
            go_unquote(&s[..end + 2]).ok()?
        };
        return Some((key, rest[1..].trim().to_string()));
    }
    let idx = s.find(':')?;
    let rest = &s[idx + 1..];
    if !rest.is_empty() && !rest.starts_with(' ') {
        return None;
    }
    let key = s[..idx].trim();
    if key.is_empty() || key.contains(['[', ']', '{', '}', '#', ',']) {
        return None;
    }
    Some((key.to_string(), rest.trim().to_string()))
}

// 💡 YAML スカラー（フロー形式含む）を読む
fn yaml_scalar(s: &str, no: usize) -> Result<Value, String> {
    let mut s = s.trim().to_string();
    // 💡 コメント除去（引用符外の " #" 以降）
    if !s.starts_with('"') && !s.starts_with('\'') {
        if let Some(idx) = s.find(" #") {
            s = s[..idx].trim().to_string();
        }
    }
    match s.as_str() {
        "" | "null" | "~" | "Null" | "NULL" => return Ok(Value::Null),
        "true" | "True" => return Ok(Value::Bool(true)),
        "false" | "False" => return Ok(Value::Bool(false)),
        _ => {}
    }
    if s.starts_with(['&', '*', '!', '|', '>']) {
        return Err(format!(
            "{}行目: YAMLのアンカー・タグ・複数行文字列は未対応です",
            no
        ));
    }
    if s.starts_with('"') {
        return match go_unquote(&s) {
            Ok(v) => Ok(Value::Str(v)),
            Err(()) => Err(format!("{}行目: 文字列が不正です: {}", no, s)),
        };
    }
    if s.starts_with('\'') {
        if s.len() < 2 || !s.ends_with('\'') {
            return Err(format!("{}行目: 文字列が不正です: {}", no, s));
        }
        return Ok(Value::Str(s[1..s.len() - 1].replace("''", "'")));
    }
    if s.starts_with('[') {
        if !s.ends_with(']') {
            return Err(format!("{}行目: フローリストが閉じていません", no));
        }
        let inner = s[1..s.len() - 1].trim();
        if inner.is_empty() {
            return Ok(list_value(Vec::new()));
        }
        let mut out = Vec::new();
        for part in split_flow(inner) {
            out.push(yaml_scalar(&part, no)?);
        }
        return Ok(list_value(out));
    }
    if s.starts_with('{') {
        if !s.ends_with('}') {
            return Err(format!("{}行目: フローマップが閉じていません", no));
        }
        let inner = s[1..s.len() - 1].trim();
        let m = new_ordered();
        if inner.is_empty() {
            return Ok(m);
        }
        for part in split_flow(inner) {
            let (k, rest) = match yaml_split_key(part.trim()) {
                Some(pair) => pair,
                None => {
                    return Err(format!(
                        "{}行目: フローマップの要素が不正です: {}",
                        no, part
                    ))
                }
            };
            let v = yaml_scalar(&rest, no)?;
            map_set(&m, &k, v);
        }
        return Ok(m);
    }
    if let Ok(f) = go_parse_float(&s.replace('_', "")) {
        return Ok(Value::Num(f));
    }
    Ok(Value::Str(s))
}

// 💡 引用符と入れ子を考慮してカンマで分ける
pub(crate) fn split_flow(s: &str) -> Vec<String> {
    let bytes = s.as_bytes();
    let mut parts = Vec::new();
    let mut depth: i32 = 0;
    let mut quote: u8 = 0;
    let mut start = 0usize;
    for i in 0..bytes.len() {
        let c = bytes[i];
        if quote != 0 {
            if c == quote && (i == 0 || bytes[i - 1] != b'\\') {
                quote = 0;
            }
            continue;
        }
        match c {
            b'"' | b'\'' => quote = c,
            b'[' | b'{' => depth += 1,
            b']' | b'}' => depth -= 1,
            b',' if depth == 0 => {
                parts.push(s[start..i].trim().to_string());
                start = i + 1;
            }
            _ => {}
        }
    }
    parts.push(s[start..].trim().to_string());
    parts
}

// 📌 TOML 部分集合パーサ
pub fn parse_toml(src: &str) -> Result<String, String> {
    let root = new_ordered();
    let mut current = root.clone();
    for (i, raw) in src.split('\n').enumerate() {
        let no = i + 1;
        let line = strip_toml_comment(raw).trim().to_string();
        if line.is_empty() {
            continue;
        }
        if line.starts_with("[[") {
            if !line.ends_with("]]") {
                return Err(format!("{}行目: 配列テーブルが不正です", no));
            }
            let path: Vec<&str> = line[2..line.len() - 2].trim().split('.').collect();
            let parent = toml_table(&root, &path[..path.len() - 1]);
            // 💡 配列テーブルの末尾キーは引用符を外さない（Go 版の挙動）
            let key = path[path.len() - 1].trim();
            let mut arr = match map_get(&parent, key) {
                Some(v) => list_items(&v).unwrap_or_default(),
                None => Vec::new(),
            };
            let item = new_ordered();
            arr.push(item.clone());
            map_set(&parent, key, list_value(arr));
            current = item;
            continue;
        }
        if line.starts_with('[') {
            if !line.ends_with(']') {
                return Err(format!("{}行目: テーブルが不正です", no));
            }
            let path: Vec<&str> = line[1..line.len() - 1].trim().split('.').collect();
            current = toml_table(&root, &path);
            continue;
        }
        let eq = match toml_eq_index(&line) {
            Some(eq) => eq,
            None => return Err(format!("{}行目: TOMLの行が不正です: {}", no, line)),
        };
        let key_part = line[..eq].trim();
        let val_part = line[eq + 1..].trim();
        let v = toml_value_parse(val_part, no)?;
        let keys: Vec<&str> = key_part.split('.').collect();
        let mut target = current.clone();
        for k in &keys[..keys.len() - 1] {
            target = toml_table(&target, &[k.trim()]);
        }
        map_set(&target, &toml_key(keys[keys.len() - 1].trim()), v);
    }
    Ok(ordered_to_uni(&root))
}

// 💡 テーブル経路を辿り、無ければ作る（配列なら末尾要素へ）
fn toml_table(root: &Value, path: &[&str]) -> Value {
    let mut cur = root.clone();
    for p in path {
        let k = toml_key(p.trim());
        match map_get(&cur, &k) {
            Some(next @ Value::Map(_)) => cur = next,
            Some(v) => {
                let descended = list_items(&v).and_then(|arr| {
                    arr.last()
                        .filter(|last| matches!(last, Value::Map(_)))
                        .cloned()
                });
                match descended {
                    Some(last) => cur = last,
                    None => {
                        let next = new_ordered();
                        map_set(&cur, &k, next.clone());
                        cur = next;
                    }
                }
            }
            None => {
                let next = new_ordered();
                map_set(&cur, &k, next.clone());
                cur = next;
            }
        }
    }
    cur
}

// 💡 TOML キーの引用符を外す
fn toml_key(s: &str) -> String {
    if s.starts_with('"') {
        if let Ok(v) = go_unquote(s) {
            return v;
        }
    }
    if s.starts_with('\'') && s.ends_with('\'') && s.len() >= 2 {
        return s[1..s.len() - 1].to_string();
    }
    s.to_string()
}

// 💡 引用符外の # 以降をコメントとして落とす
fn strip_toml_comment(s: &str) -> &str {
    let bytes = s.as_bytes();
    let mut quote: u8 = 0;
    for i in 0..bytes.len() {
        let c = bytes[i];
        if quote != 0 {
            if c == quote && (quote == b'\'' || i == 0 || bytes[i - 1] != b'\\') {
                quote = 0;
            }
            continue;
        }
        if c == b'"' || c == b'\'' {
            quote = c;
        }
        if c == b'#' {
            return &s[..i];
        }
    }
    s
}

// 💡 引用符外の最初の = の位置
fn toml_eq_index(s: &str) -> Option<usize> {
    let bytes = s.as_bytes();
    let mut quote: u8 = 0;
    for i in 0..bytes.len() {
        let c = bytes[i];
        if quote != 0 {
            if c == quote && (quote == b'\'' || i == 0 || bytes[i - 1] != b'\\') {
                quote = 0;
            }
            continue;
        }
        if c == b'"' || c == b'\'' {
            quote = c;
        }
        if c == b'=' {
            return Some(i);
        }
    }
    None
}

// 💡 TOML の値を読む（日時等は文字列として取り込む）
fn toml_value_parse(s: &str, no: usize) -> Result<Value, String> {
    let s = s.trim();
    if s.starts_with("\"\"\"") || s.starts_with("'''") {
        return Err(format!("{}行目: TOMLの複数行文字列は未対応です", no));
    }
    if s.starts_with('"') {
        return match go_unquote(s) {
            Ok(v) => Ok(Value::Str(v)),
            Err(()) => Err(format!("{}行目: 文字列が不正です: {}", no, s)),
        };
    }
    if s.starts_with('\'') {
        if s.len() < 2 || !s.ends_with('\'') {
            return Err(format!("{}行目: 文字列が不正です: {}", no, s));
        }
        return Ok(Value::Str(s[1..s.len() - 1].to_string()));
    }
    if s == "true" {
        return Ok(Value::Bool(true));
    }
    if s == "false" {
        return Ok(Value::Bool(false));
    }
    if s.starts_with('[') {
        if !s.ends_with(']') {
            return Err(format!(
                "{}行目: 配列が閉じていません（複数行配列は未対応）",
                no
            ));
        }
        let inner = s[1..s.len() - 1].trim();
        if inner.is_empty() {
            return Ok(list_value(Vec::new()));
        }
        let mut out = Vec::new();
        for part in split_flow(inner) {
            if part.trim().is_empty() {
                continue;
            }
            out.push(toml_value_parse(&part, no)?);
        }
        return Ok(list_value(out));
    }
    if s.starts_with('{') {
        if !s.ends_with('}') {
            return Err(format!("{}行目: インラインテーブルが閉じていません", no));
        }
        let inner = s[1..s.len() - 1].trim();
        let m = new_ordered();
        if inner.is_empty() {
            return Ok(m);
        }
        for part in split_flow(inner) {
            let eq = match toml_eq_index(&part) {
                Some(eq) => eq,
                None => {
                    return Err(format!(
                        "{}行目: インラインテーブルの要素が不正です: {}",
                        no, part
                    ))
                }
            };
            let v = toml_value_parse(part[eq + 1..].trim(), no)?;
            map_set(&m, &toml_key(part[..eq].trim()), v);
        }
        return Ok(m);
    }
    if let Ok(f) = go_parse_float(&s.replace('_', "")) {
        return Ok(Value::Num(f));
    }
    // 💡 日時等は文字列として取り込む
    Ok(Value::Str(s.to_string()))
}
