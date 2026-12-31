// 📌 データ形式への変換と逆変換
use crate::interp::{stringify, Env, OrderedMap, Value};
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

// 💡 環境の変数を宣言順の順序保持マップにする
fn env_data(env: &Env) -> Value {
    let mut keys = Vec::new();
    let mut vals = HashMap::new();
    for k in &env.order {
        keys.push(k.clone());
        vals.insert(k.clone(), env.vars.get(k).cloned().unwrap_or(Value::Null));
    }
    Value::Map(Rc::new(RefCell::new(OrderedMap { keys, vals })))
}

// 💡 マップの中身を宣言順のペア列として取り出す
pub(crate) fn map_entries(v: &Value) -> Option<Vec<(String, Value)>> {
    if let Value::Map(m) = v {
        let m = m.borrow();
        Some(
            m.keys
                .iter()
                .map(|k| (k.clone(), m.vals.get(k).cloned().unwrap_or(Value::Null)))
                .collect(),
        )
    } else {
        None
    }
}

// 💡 リストの中身を取り出す
pub(crate) fn list_items(v: &Value) -> Option<Vec<Value>> {
    if let Value::List(l) = v {
        Some(l.borrow().clone())
    } else {
        None
    }
}

// 💡 Go の strconv.Quote 相当（印刷可能文字はそのまま残す）
pub(crate) fn go_quote(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\u{7}' => out.push_str("\\a"),
            '\u{8}' => out.push_str("\\b"),
            '\u{c}' => out.push_str("\\f"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            '\u{b}' => out.push_str("\\v"),
            _ if is_go_print(c) => out.push(c),
            _ => {
                let n = c as u32;
                if n < 0x80 {
                    out.push_str(&format!("\\x{:02x}", n));
                } else if n < 0x10000 {
                    out.push_str(&format!("\\u{:04x}", n));
                } else {
                    out.push_str(&format!("\\U{:08x}", n));
                }
            }
        }
    }
    out.push('"');
    out
}

// 💡 Go の strconv.IsPrint の近似（空白は ASCII スペースのみ印刷可能）
fn is_go_print(c: char) -> bool {
    if c == ' ' {
        return true;
    }
    if c.is_control() || c.is_whitespace() {
        return false;
    }
    !matches!(c,
        '\u{00ad}' | '\u{061c}' | '\u{180e}' | '\u{200b}'..='\u{200f}'
        | '\u{202a}'..='\u{202e}' | '\u{2060}'..='\u{2064}'
        | '\u{feff}' | '\u{fff0}'..='\u{ffff}')
}

// 💡 Go の strconv.Unquote 相当（二重引用符文字列のみ）
pub(crate) fn go_unquote(s: &str) -> Result<String, ()> {
    let bytes = s.as_bytes();
    if bytes.len() < 2 || bytes[0] != b'"' || bytes[bytes.len() - 1] != b'"' {
        return Err(());
    }
    let inner = &s[1..s.len() - 1];
    let mut out: Vec<u8> = Vec::with_capacity(inner.len());
    let mut chars = inner.char_indices().peekable();
    while let Some((_, c)) = chars.next() {
        match c {
            '"' | '\n' => return Err(()),
            '\\' => {
                let (_, e) = chars.next().ok_or(())?;
                match e {
                    'a' => out.push(0x07),
                    'b' => out.push(0x08),
                    'f' => out.push(0x0c),
                    'n' => out.push(b'\n'),
                    'r' => out.push(b'\r'),
                    't' => out.push(b'\t'),
                    'v' => out.push(0x0b),
                    '\\' => out.push(b'\\'),
                    '\'' => out.push(b'\''),
                    '"' => out.push(b'"'),
                    'x' => {
                        let v = read_hex(&mut chars, 2)?;
                        out.push(v as u8);
                    }
                    'u' => {
                        let v = read_hex(&mut chars, 4)?;
                        push_codepoint(&mut out, v);
                    }
                    'U' => {
                        let v = read_hex(&mut chars, 8)?;
                        if v > 0x10ffff {
                            return Err(());
                        }
                        push_codepoint(&mut out, v);
                    }
                    '0'..='7' => {
                        let mut v = e as u32 - '0' as u32;
                        for _ in 0..2 {
                            let (_, d) = chars.next().ok_or(())?;
                            if !('0'..='7').contains(&d) {
                                return Err(());
                            }
                            v = v * 8 + (d as u32 - '0' as u32);
                        }
                        if v > 0xff {
                            return Err(());
                        }
                        out.push(v as u8);
                    }
                    _ => return Err(()),
                }
            }
            _ => {
                let mut buf = [0u8; 4];
                out.extend_from_slice(c.encode_utf8(&mut buf).as_bytes());
            }
        }
    }
    Ok(String::from_utf8_lossy(&out).into_owned())
}

// 💡 16進エスケープの桁を読む
fn read_hex(
    chars: &mut std::iter::Peekable<std::str::CharIndices<'_>>,
    n: usize,
) -> Result<u32, ()> {
    let mut v: u32 = 0;
    for _ in 0..n {
        let (_, d) = chars.next().ok_or(())?;
        let digit = d.to_digit(16).ok_or(())?;
        v = v * 16 + digit;
    }
    Ok(v)
}

// 💡 コードポイントを UTF-8 で積む（サロゲートは置換文字）
fn push_codepoint(out: &mut Vec<u8>, v: u32) {
    let c = char::from_u32(v).unwrap_or('\u{fffd}');
    let mut buf = [0u8; 4];
    out.extend_from_slice(c.encode_utf8(&mut buf).as_bytes());
}

// 💡 Go の strconv.ParseFloat 相当（16進浮動小数点・inf・NaN 対応、範囲外はエラー）
pub(crate) fn go_parse_float(s: &str) -> Result<f64, ()> {
    if s.is_empty() {
        return Err(());
    }
    // 💡 アンダースコアは Go リテラルの区切りとしてのみ許す
    let cleaned;
    let s = if s.contains('_') {
        if !valid_underscores(s) {
            return Err(());
        }
        cleaned = s.replace('_', "");
        &cleaned
    } else {
        s
    };
    let lower = s.to_ascii_lowercase();
    match lower.as_str() {
        "inf" | "+inf" | "infinity" | "+infinity" => return Ok(f64::INFINITY),
        "-inf" | "-infinity" => return Ok(f64::NEG_INFINITY),
        "nan" => return Ok(f64::NAN),
        _ => {}
    }
    // 💡 16進浮動小数点（0x1.8p1 形式、p 指数が必須）
    let (sign, rest) = match s.strip_prefix('-') {
        Some(r) => (-1.0, r),
        None => (1.0, s.strip_prefix('+').unwrap_or(s)),
    };
    if let Some(hex) = rest.strip_prefix("0x").or_else(|| rest.strip_prefix("0X")) {
        return parse_hex_float(hex).map(|v| sign * v);
    }
    if !valid_decimal_float(s) {
        return Err(());
    }
    let v: f64 = s.parse().map_err(|_| ())?;
    // 💡 オーバーフロー・アンダーフローは Go では ErrRange になる
    if v.is_infinite() {
        return Err(());
    }
    if v == 0.0 && s.chars().any(|c| ('1'..='9').contains(&c)) {
        // 💡 指数部だけの非ゼロは除く（仮数部が非ゼロならアンダーフロー）
        let mantissa = s.split(['e', 'E']).next().unwrap_or("");
        if mantissa.chars().any(|c| ('1'..='9').contains(&c)) {
            return Err(());
        }
    }
    Ok(v)
}

// 💡 アンダースコアが数字の間にあるかを見る
fn valid_underscores(s: &str) -> bool {
    let bytes = s.as_bytes();
    for i in 0..bytes.len() {
        if bytes[i] == b'_' {
            let prev_ok = i > 0 && (bytes[i - 1].is_ascii_alphanumeric());
            let next_ok = i + 1 < bytes.len() && bytes[i + 1].is_ascii_alphanumeric();
            if !prev_ok || !next_ok {
                return false;
            }
        }
    }
    true
}

// 💡 10進浮動小数点の字句検査（Rust の parse より厳しく Go に合わせる）
fn valid_decimal_float(s: &str) -> bool {
    let b = s.as_bytes();
    let mut i = 0;
    if i < b.len() && (b[i] == b'+' || b[i] == b'-') {
        i += 1;
    }
    let mut digits = 0;
    while i < b.len() && b[i].is_ascii_digit() {
        i += 1;
        digits += 1;
    }
    if i < b.len() && b[i] == b'.' {
        i += 1;
        while i < b.len() && b[i].is_ascii_digit() {
            i += 1;
            digits += 1;
        }
    }
    if digits == 0 {
        return false;
    }
    if i < b.len() && (b[i] == b'e' || b[i] == b'E') {
        i += 1;
        if i < b.len() && (b[i] == b'+' || b[i] == b'-') {
            i += 1;
        }
        let mut exp_digits = 0;
        while i < b.len() && b[i].is_ascii_digit() {
            i += 1;
            exp_digits += 1;
        }
        if exp_digits == 0 {
            return false;
        }
    }
    i == b.len()
}

// 💡 16進浮動小数点の仮数部と指数部を読む
fn parse_hex_float(hex: &str) -> Result<f64, ()> {
    let (mantissa, exp) = match hex.find(['p', 'P']) {
        Some(idx) => (&hex[..idx], &hex[idx + 1..]),
        None => return Err(()),
    };
    let exp: i32 = exp.parse().map_err(|_| ())?;
    let mut parts = mantissa.splitn(2, '.');
    let int_part = parts.next().unwrap_or("");
    let frac_part = parts.next().unwrap_or("");
    if int_part.is_empty() && frac_part.is_empty() {
        return Err(());
    }
    let mut v = 0.0f64;
    for c in int_part.chars() {
        v = v * 16.0 + c.to_digit(16).ok_or(())? as f64;
    }
    let mut scale = 1.0 / 16.0;
    for c in frac_part.chars() {
        v += c.to_digit(16).ok_or(())? as f64 * scale;
        scale /= 16.0;
    }
    let v = v * 2f64.powi(exp);
    if v.is_infinite() && mantissa.chars().any(|c| c != '0' && c != '.') {
        return Err(());
    }
    Ok(v)
}

// 💡 Go の html.EscapeString 相当
fn html_escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '\'' => out.push_str("&#39;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&#34;"),
            _ => out.push(c),
        }
    }
    out
}

// 📌 JSON 出力（順序保持のため手書き）
fn write_json(sb: &mut String, v: &Value, indent: &str) {
    match v {
        Value::Map(_) => {
            let entries = map_entries(v).unwrap();
            if entries.is_empty() {
                sb.push_str("{}");
                return;
            }
            sb.push_str("{\n");
            let n = entries.len();
            for (i, (k, val)) in entries.iter().enumerate() {
                sb.push_str(&format!("{}  {}: ", indent, go_quote(k)));
                write_json(sb, val, &format!("{}  ", indent));
                if i < n - 1 {
                    sb.push(',');
                }
                sb.push('\n');
            }
            sb.push_str(&format!("{}}}", indent));
        }
        Value::List(_) => {
            let items = list_items(v).unwrap();
            if items.is_empty() {
                sb.push_str("[]");
                return;
            }
            sb.push_str("[\n");
            let n = items.len();
            for (i, e) in items.iter().enumerate() {
                sb.push_str(&format!("{}  ", indent));
                write_json(sb, e, &format!("{}  ", indent));
                if i < n - 1 {
                    sb.push(',');
                }
                sb.push('\n');
            }
            sb.push_str(&format!("{}]", indent));
        }
        Value::Str(x) => sb.push_str(&go_quote(x)),
        Value::Num(_) | Value::Bool(_) => sb.push_str(&stringify(v)),
        Value::Null => sb.push_str("null"),
        _ => sb.push_str(&go_quote(&stringify(v))),
    }
}

// 💡 YAML のスカラー表記
fn scalar_yaml(v: &Value) -> String {
    match v {
        Value::Str(x) => go_quote(x),
        Value::Null => "null".to_string(),
        _ => stringify(v),
    }
}

// 📌 YAML 出力
fn write_yaml(sb: &mut String, v: &Value, indent: &str) {
    match v {
        Value::Map(_) => {
            for (k, val) in map_entries(v).unwrap() {
                match &val {
                    Value::Map(_) | Value::List(_) => {
                        sb.push_str(&format!("{}{}:\n", indent, k));
                        write_yaml(sb, &val, &format!("{}  ", indent));
                    }
                    _ => {
                        sb.push_str(&format!("{}{}: {}\n", indent, k, scalar_yaml(&val)));
                    }
                }
            }
        }
        Value::List(_) => {
            for e in list_items(v).unwrap() {
                match &e {
                    Value::Map(_) | Value::List(_) => {
                        sb.push_str(&format!("{}-\n", indent));
                        write_yaml(sb, &e, &format!("{}  ", indent));
                    }
                    _ => {
                        sb.push_str(&format!("{}- {}\n", indent, scalar_yaml(&e)));
                    }
                }
            }
        }
        _ => sb.push_str(&format!("{}{}\n", indent, scalar_yaml(v))),
    }
}

// 📌 TOML 出力
fn write_toml(sb: &mut String, data: &Value) -> Result<(), String> {
    write_toml_table(sb, data, "");
    Ok(())
}

// 💡 write_toml_table は入れ子テーブルを [a.b.c] 形式で再帰的に出す。
// 各階層で通常キーをテーブルより先に出す（後続キーが配下になるのを防ぐ）。
fn write_toml_table(sb: &mut String, data: &Value, prefix: &str) {
    let mut entries = map_entries(data).unwrap_or_default();
    entries.sort_by_key(|(_, v)| matches!(v, Value::Map(_)));
    for (k, v) in &entries {
        if !matches!(v, Value::Map(_)) {
            sb.push_str(&format!("{} = {}\n", k, toml_value(v)));
        }
    }
    for (k, v) in &entries {
        if matches!(v, Value::Map(_)) {
            let path = if prefix.is_empty() {
                k.clone()
            } else {
                format!("{}.{}", prefix, k)
            };
            sb.push_str(&format!("\n[{}]\n", path));
            write_toml_table(sb, v, &path);
        }
    }
}

// 💡 TOML の値表記
fn toml_value(v: &Value) -> String {
    match v {
        Value::Str(x) => go_quote(x),
        Value::List(_) => {
            let parts: Vec<String> = list_items(v).unwrap().iter().map(toml_value).collect();
            format!("[{}]", parts.join(", "))
        }
        Value::Map(_) => {
            let parts: Vec<String> = map_entries(v)
                .unwrap()
                .iter()
                .map(|(k, val)| format!("{} = {}", k, toml_value(val)))
                .collect();
            format!("{{{}}}", parts.join(", "))
        }
        Value::Null => "\"\"".to_string(),
        _ => stringify(v),
    }
}

// 📌 XML 出力
fn write_xml(sb: &mut String, name: &str, v: &Value, indent: &str) {
    match v {
        Value::Map(_) => {
            sb.push_str(&format!("{}<{}>\n", indent, name));
            for (k, val) in map_entries(v).unwrap() {
                write_xml(sb, &k, &val, &format!("{}  ", indent));
            }
            sb.push_str(&format!("{}</{}>\n", indent, name));
        }
        Value::List(_) => {
            for e in list_items(v).unwrap() {
                write_xml(sb, name, &e, indent);
            }
        }
        _ => sb.push_str(&format!(
            "{}<{}>{}</{}>\n",
            indent,
            name,
            html_escape(&stringify(v)),
            name
        )),
    }
}

// 💡 Go の encoding/csv のフィールド引用要否
fn csv_field_needs_quotes(field: &str) -> bool {
    if field.is_empty() {
        return false;
    }
    if field == "\\." {
        return true;
    }
    if field.contains([',', '"', '\r', '\n']) {
        return true;
    }
    field
        .chars()
        .next()
        .map(|c| c.is_whitespace())
        .unwrap_or(false)
}

// 💡 CSV の1レコードを書く
fn write_csv_record(sb: &mut String, rec: &[String]) {
    for (i, field) in rec.iter().enumerate() {
        if i > 0 {
            sb.push(',');
        }
        if csv_field_needs_quotes(field) {
            sb.push('"');
            sb.push_str(&field.replace('"', "\"\""));
            sb.push('"');
        } else {
            sb.push_str(field);
        }
    }
    sb.push('\n');
}

// 📌 環境データを指定形式へ変換する
pub fn convert_format(env: &Env, format: &str) -> Result<String, String> {
    let data = env_data(env);
    let mut sb = String::new();
    match format {
        "json" => {
            write_json(&mut sb, &data, "");
            sb.push('\n');
        }
        "yaml" => write_yaml(&mut sb, &data, ""),
        "toml" => write_toml(&mut sb, &data)?,
        "xml" => {
            sb.push_str("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n");
            write_xml(&mut sb, "root", &data, "");
        }
        "csv" => {
            // 💡 リスト型変数のうち最初のものを表として出す
            let mut rows: Option<Vec<Value>> = None;
            for (_, v) in map_entries(&data).unwrap() {
                if let Some(list) = list_items(&v) {
                    if !list.is_empty() && matches!(list[0], Value::Map(_)) {
                        rows = Some(list);
                        break;
                    }
                }
            }
            let rows = match rows {
                Some(r) => r,
                None => return Err("CSV変換には辞書のリスト変数が必要です".to_string()),
            };
            let cols: Vec<String> = map_entries(&rows[0])
                .unwrap()
                .into_iter()
                .map(|(k, _)| k)
                .collect();
            write_csv_record(&mut sb, &cols);
            for r in &rows {
                let entries = map_entries(r).unwrap_or_default();
                let rec: Vec<String> = cols
                    .iter()
                    .map(|c| {
                        let v = entries
                            .iter()
                            .find(|(k, _)| k == c)
                            .map(|(_, v)| v.clone())
                            .unwrap_or(Value::Null);
                        stringify(&v)
                    })
                    .collect();
                write_csv_record(&mut sb, &rec);
            }
        }
        "markdown" => {
            sb.push_str("# Data\n\n");
            for (k, v) in map_entries(&data).unwrap() {
                sb.push_str(&format!("- **{}**: {}\n", k, stringify(&v)));
            }
        }
        "html" => {
            sb.push_str("<!DOCTYPE html>\n<html lang=\"ja\"><head><meta charset=\"utf-8\"><title>Data</title></head><body>\n<dl>\n");
            for (k, v) in map_entries(&data).unwrap() {
                sb.push_str(&format!(
                    "<dt>{}</dt><dd>{}</dd>\n",
                    html_escape(&k),
                    html_escape(&stringify(&v))
                ));
            }
            sb.push_str("</dl>\n</body></html>\n");
        }
        _ => return Err(format!("未対応の形式です: {}", format)),
    }
    Ok(sb)
}

// 📌 逆変換: 値を UniLang リテラルにする（マップのキーはソート）
pub fn uni_literal(v: &Value) -> String {
    match v {
        Value::Map(_) => {
            let mut entries = map_entries(v).unwrap();
            entries.sort_by(|a, b| a.0.cmp(&b.0));
            let parts: Vec<String> = entries
                .iter()
                .map(|(k, val)| format!("{}: {}", go_quote(k), uni_literal(val)))
                .collect();
            format!("{{{}}}", parts.join(", "))
        }
        Value::List(_) => {
            let parts: Vec<String> = list_items(v).unwrap().iter().map(uni_literal).collect();
            format!("[{}]", parts.join(", "))
        }
        Value::Str(x) => go_quote(x),
        Value::Num(_) | Value::Bool(_) => stringify(v),
        Value::Null => "null".to_string(),
        _ => go_quote(&stringify(v)),
    }
}

// 📌 JSON パーサ（Go の encoding/json のエラー文面に寄せる）
struct JsonParser<'a> {
    bytes: &'a [u8],
    pos: usize,
}

// 💡 Go の quoteChar 相当（エラー文面用）
fn quote_char(b: u8) -> String {
    match b {
        b'\'' => "'\\''".to_string(),
        b'"' => "'\"'".to_string(),
        0x07 => "'\\a'".to_string(),
        0x08 => "'\\b'".to_string(),
        0x0c => "'\\f'".to_string(),
        b'\n' => "'\\n'".to_string(),
        b'\r' => "'\\r'".to_string(),
        b'\t' => "'\\t'".to_string(),
        0x0b => "'\\v'".to_string(),
        0x20..=0x7e => format!("'{}'", b as char),
        _ => format!("'\\x{:02x}'", b),
    }
}

impl<'a> JsonParser<'a> {
    // 💡 空白を読み飛ばす
    fn skip_ws(&mut self) {
        while self.pos < self.bytes.len()
            && matches!(self.bytes[self.pos], b' ' | b'\t' | b'\r' | b'\n')
        {
            self.pos += 1;
        }
    }

    // 💡 現在位置のバイトを見る
    fn peek(&self) -> Option<u8> {
        self.bytes.get(self.pos).copied()
    }

    // 💡 不正文字エラーを作る
    fn invalid(&self, context: &str) -> String {
        match self.peek() {
            Some(b) => format!("invalid character {} {}", quote_char(b), context),
            None => "unexpected end of JSON input".to_string(),
        }
    }

    // 💡 値を1つ読む
    fn parse_value(&mut self) -> Result<Value, String> {
        self.skip_ws();
        match self.peek() {
            None => Err("unexpected end of JSON input".to_string()),
            Some(b'{') => self.parse_object(),
            Some(b'[') => self.parse_array(),
            Some(b'"') => Ok(Value::Str(self.parse_string()?)),
            Some(b't') => self.parse_literal("true", Value::Bool(true)),
            Some(b'f') => self.parse_literal("false", Value::Bool(false)),
            Some(b'n') => self.parse_literal("null", Value::Null),
            Some(b'-') | Some(b'0'..=b'9') => self.parse_number(),
            Some(_) => Err(self.invalid("looking for beginning of value")),
        }
    }

    // 💡 true/false/null リテラルを読む
    fn parse_literal(&mut self, lit: &str, v: Value) -> Result<Value, String> {
        for (i, expect) in lit.bytes().enumerate() {
            match self.peek() {
                None => return Err("unexpected end of JSON input".to_string()),
                Some(b) if b == expect => self.pos += 1,
                Some(b) => {
                    return Err(format!(
                        "invalid character {} in literal {} (expecting '{}')",
                        quote_char(b),
                        lit,
                        expect as char
                    ));
                }
            }
            let _ = i;
        }
        Ok(v)
    }

    // 💡 数値を読む（Go のスキャナの文脈名に合わせる）
    fn parse_number(&mut self) -> Result<Value, String> {
        let start = self.pos;
        if self.peek() == Some(b'-') {
            self.pos += 1;
            match self.peek() {
                None => return Err("unexpected end of JSON input".to_string()),
                Some(b'0'..=b'9') => {}
                Some(_) => return Err(self.invalid("in numeric literal")),
            }
        }
        // 💡 整数部（先行ゼロの直後の数字は不正）
        if self.peek() == Some(b'0') {
            self.pos += 1;
            if matches!(self.peek(), Some(b'0'..=b'9')) {
                return Err(self.invalid("in numeric literal"));
            }
        } else {
            while matches!(self.peek(), Some(b'0'..=b'9')) {
                self.pos += 1;
            }
        }
        // 💡 小数部
        if self.peek() == Some(b'.') {
            self.pos += 1;
            match self.peek() {
                None => return Err("unexpected end of JSON input".to_string()),
                Some(b'0'..=b'9') => {}
                Some(_) => return Err(self.invalid("after decimal point in numeric literal")),
            }
            while matches!(self.peek(), Some(b'0'..=b'9')) {
                self.pos += 1;
            }
        }
        // 💡 指数部
        if matches!(self.peek(), Some(b'e') | Some(b'E')) {
            self.pos += 1;
            if matches!(self.peek(), Some(b'+') | Some(b'-')) {
                self.pos += 1;
            }
            match self.peek() {
                None => return Err("unexpected end of JSON input".to_string()),
                Some(b'0'..=b'9') => {}
                Some(_) => return Err(self.invalid("in exponent of numeric literal")),
            }
            while matches!(self.peek(), Some(b'0'..=b'9')) {
                self.pos += 1;
            }
        }
        let text = std::str::from_utf8(&self.bytes[start..self.pos]).unwrap();
        let v: f64 = text.parse().map_err(|_| {
            format!(
                "json: cannot unmarshal number {} into Go value of type float64",
                text
            )
        })?;
        if v.is_infinite() {
            return Err(format!(
                "json: cannot unmarshal number {} into Go value of type float64",
                text
            ));
        }
        Ok(Value::Num(v))
    }

    // 💡 文字列を読む（サロゲートペア・単独サロゲートは置換文字）
    fn parse_string(&mut self) -> Result<String, String> {
        self.pos += 1;
        let mut out: Vec<u8> = Vec::new();
        loop {
            let b = match self.peek() {
                None => return Err("unexpected end of JSON input".to_string()),
                Some(b) => b,
            };
            match b {
                b'"' => {
                    self.pos += 1;
                    return Ok(String::from_utf8_lossy(&out).into_owned());
                }
                b'\\' => {
                    self.pos += 1;
                    let e = match self.peek() {
                        None => return Err("unexpected end of JSON input".to_string()),
                        Some(e) => e,
                    };
                    self.pos += 1;
                    match e {
                        b'"' => out.push(b'"'),
                        b'\\' => out.push(b'\\'),
                        b'/' => out.push(b'/'),
                        b'b' => out.push(0x08),
                        b'f' => out.push(0x0c),
                        b'n' => out.push(b'\n'),
                        b'r' => out.push(b'\r'),
                        b't' => out.push(b'\t'),
                        b'u' => {
                            let cp = self.parse_hex4()?;
                            if (0xd800..0xdc00).contains(&cp) {
                                // 💡 高位サロゲートの直後の \uXXXX を見る
                                if self.peek() == Some(b'\\')
                                    && self.bytes.get(self.pos + 1) == Some(&b'u')
                                {
                                    let save = self.pos;
                                    self.pos += 2;
                                    match self.parse_hex4() {
                                        Ok(lo) if (0xdc00..0xe000).contains(&lo) => {
                                            let c = 0x10000 + ((cp - 0xd800) << 10) + (lo - 0xdc00);
                                            push_codepoint(&mut out, c);
                                        }
                                        Ok(_) => {
                                            push_codepoint(&mut out, 0xfffd);
                                            self.pos = save;
                                        }
                                        Err(e) => return Err(e),
                                    }
                                } else {
                                    push_codepoint(&mut out, 0xfffd);
                                }
                            } else if (0xdc00..0xe000).contains(&cp) {
                                push_codepoint(&mut out, 0xfffd);
                            } else {
                                push_codepoint(&mut out, cp);
                            }
                        }
                        _ => {
                            return Err(format!(
                                "invalid character {} in string escape code",
                                quote_char(e)
                            ))
                        }
                    }
                }
                0x00..=0x1f => {
                    return Err(format!(
                        "invalid character {} in string literal",
                        quote_char(b)
                    ))
                }
                _ => {
                    out.push(b);
                    self.pos += 1;
                }
            }
        }
    }

    // 💡 \u の16進4桁を読む
    fn parse_hex4(&mut self) -> Result<u32, String> {
        let mut v: u32 = 0;
        for _ in 0..4 {
            match self.peek() {
                None => return Err("unexpected end of JSON input".to_string()),
                Some(b) => {
                    let d = (b as char).to_digit(16).ok_or_else(|| {
                        format!(
                            "invalid character {} in \\u hexadecimal character escape",
                            quote_char(b)
                        )
                    })?;
                    v = v * 16 + d;
                    self.pos += 1;
                }
            }
        }
        Ok(v)
    }

    // 💡 オブジェクトを読む（重複キーは後勝ち、順序は初出位置）
    fn parse_object(&mut self) -> Result<Value, String> {
        self.pos += 1;
        let map = Value::Map(Rc::new(RefCell::new(OrderedMap {
            keys: Vec::new(),
            vals: HashMap::new(),
        })));
        self.skip_ws();
        if self.peek() == Some(b'}') {
            self.pos += 1;
            return Ok(map);
        }
        loop {
            self.skip_ws();
            match self.peek() {
                None => return Err("unexpected end of JSON input".to_string()),
                Some(b'"') => {}
                Some(_) => return Err(self.invalid("looking for beginning of object key string")),
            }
            let key = self.parse_string()?;
            self.skip_ws();
            match self.peek() {
                None => return Err("unexpected end of JSON input".to_string()),
                Some(b':') => self.pos += 1,
                Some(_) => return Err(self.invalid("after object key")),
            }
            let val = self.parse_value()?;
            if let Value::Map(m) = &map {
                let mut m = m.borrow_mut();
                if !m.vals.contains_key(&key) {
                    m.keys.push(key.clone());
                }
                m.vals.insert(key, val);
            }
            self.skip_ws();
            match self.peek() {
                None => return Err("unexpected end of JSON input".to_string()),
                Some(b',') => self.pos += 1,
                Some(b'}') => {
                    self.pos += 1;
                    return Ok(map);
                }
                Some(_) => return Err(self.invalid("after object key:value pair")),
            }
        }
    }

    // 💡 配列を読む
    fn parse_array(&mut self) -> Result<Value, String> {
        self.pos += 1;
        let mut items = Vec::new();
        self.skip_ws();
        if self.peek() == Some(b']') {
            self.pos += 1;
            return Ok(Value::List(Rc::new(RefCell::new(items))));
        }
        loop {
            let val = self.parse_value()?;
            items.push(val);
            self.skip_ws();
            match self.peek() {
                None => return Err("unexpected end of JSON input".to_string()),
                Some(b',') => self.pos += 1,
                Some(b']') => {
                    self.pos += 1;
                    return Ok(Value::List(Rc::new(RefCell::new(items))));
                }
                Some(_) => return Err(self.invalid("after array element")),
            }
        }
    }
}

// 💡 JSON 全体を読む（末尾の余分な文字もエラー）
fn parse_json(src: &str) -> Result<Value, String> {
    let mut p = JsonParser {
        bytes: src.as_bytes(),
        pos: 0,
    };
    let v = p.parse_value()?;
    p.skip_ws();
    if p.pos < p.bytes.len() {
        return Err(p.invalid("after top-level value"));
    }
    Ok(v)
}

// 📌 CSV パーサ（Go の encoding/csv 準拠）
fn parse_csv(src: &str) -> Result<Vec<Vec<String>>, String> {
    let bytes = src.as_bytes();
    let mut records: Vec<Vec<String>> = Vec::new();
    let mut pos = 0usize;
    let mut line = 1usize;
    let mut expected_fields: Option<usize> = None;
    while pos < bytes.len() {
        // 💡 空行は読み飛ばす
        if bytes[pos] == b'\n' {
            pos += 1;
            line += 1;
            continue;
        }
        if bytes[pos] == b'\r' && bytes.get(pos + 1) == Some(&b'\n') {
            pos += 2;
            line += 1;
            continue;
        }
        let record_line = line;
        let mut record: Vec<String> = Vec::new();
        loop {
            let (field, next) = parse_csv_field(src, pos, &mut line, record_line)?;
            record.push(field);
            pos = next;
            match bytes.get(pos) {
                Some(b',') => {
                    pos += 1;
                    // 💡 行末・末尾のカンマは空フィールドを足す
                    match bytes.get(pos) {
                        None => {
                            record.push(String::new());
                            break;
                        }
                        Some(b'\n') => {
                            record.push(String::new());
                            pos += 1;
                            line += 1;
                            break;
                        }
                        Some(b'\r') if bytes.get(pos + 1) == Some(&b'\n') => {
                            record.push(String::new());
                            pos += 2;
                            line += 1;
                            break;
                        }
                        _ => continue,
                    }
                }
                Some(b'\n') => {
                    pos += 1;
                    line += 1;
                    break;
                }
                Some(b'\r') if bytes.get(pos + 1) == Some(&b'\n') => {
                    pos += 2;
                    line += 1;
                    break;
                }
                None => break,
                _ => break,
            }
        }
        match expected_fields {
            None => expected_fields = Some(record.len()),
            Some(n) if n != record.len() => {
                return Err(format!(
                    "record on line {}: wrong number of fields",
                    record_line
                ));
            }
            _ => {}
        }
        records.push(record);
    }
    Ok(records)
}

// 💡 CSV の1フィールドを読む（次位置を返す）
fn parse_csv_field(
    src: &str,
    start: usize,
    line: &mut usize,
    record_line: usize,
) -> Result<(String, usize), String> {
    let bytes = src.as_bytes();
    if bytes.get(start) == Some(&b'"') {
        // 💡 引用フィールド（"" は引用符1つ、改行も含められる）
        let mut out: Vec<u8> = Vec::new();
        let mut pos = start + 1;
        loop {
            match bytes.get(pos) {
                None => {
                    return Err(format!(
                        "record on line {}; parse error on line {}, column {}: extraneous or missing \" in quoted-field",
                        record_line,
                        line,
                        pos - line_start(src, pos) + 1
                    ));
                }
                Some(b'"') => {
                    if bytes.get(pos + 1) == Some(&b'"') {
                        out.push(b'"');
                        pos += 2;
                    } else {
                        pos += 1;
                        // 💡 閉じ引用符の直後は区切り・改行・末尾のみ
                        match bytes.get(pos) {
                            None | Some(b',') | Some(b'\n') => {
                                return Ok((String::from_utf8_lossy(&out).into_owned(), pos));
                            }
                            Some(b'\r') if bytes.get(pos + 1) == Some(&b'\n') => {
                                return Ok((String::from_utf8_lossy(&out).into_owned(), pos));
                            }
                            _ => {
                                return Err(format!(
                                    "record on line {}; parse error on line {}, column {}: extraneous or missing \" in quoted-field",
                                    record_line,
                                    line,
                                    pos - line_start(src, pos) + 1
                                ));
                            }
                        }
                    }
                }
                Some(b'\n') => {
                    out.push(b'\n');
                    pos += 1;
                    *line += 1;
                }
                Some(b'\r') if bytes.get(pos + 1) == Some(&b'\n') => {
                    // 💡 引用内の CRLF は LF に正規化される
                    out.push(b'\n');
                    pos += 2;
                    *line += 1;
                }
                Some(&b) => {
                    out.push(b);
                    pos += 1;
                }
            }
        }
    }
    // 💡 非引用フィールド（引用符が混ざるとエラー）
    let mut pos = start;
    while let Some(&b) = bytes.get(pos) {
        match b {
            b',' | b'\n' => break,
            b'\r' if bytes.get(pos + 1) == Some(&b'\n') => break,
            b'"' => {
                return Err(format!(
                    "record on line {}; parse error on line {}, column {}: bare \" in non-quoted-field",
                    record_line,
                    line,
                    pos - line_start(src, pos) + 1
                ));
            }
            _ => pos += 1,
        }
    }
    Ok((src[start..pos].to_string(), pos))
}

// 💡 指定位置を含む行の開始位置（エラー列番号用）
fn line_start(src: &str, pos: usize) -> usize {
    src.as_bytes()[..pos]
        .iter()
        .rposition(|&b| b == b'\n')
        .map(|i| i + 1)
        .unwrap_or(0)
}

// 📌 逆変換の振り分け（JSON/CSV/YAML/TOML/全13言語）
pub fn from_format(format: &str, src: &str) -> Result<String, String> {
    match format {
        "json" => {
            let v = parse_json(src)?;
            if let Some(mut entries) = map_entries(&v) {
                entries.sort_by(|a, b| a.0.cmp(&b.0));
                let mut sb = String::new();
                for (k, val) in &entries {
                    sb.push_str(&format!("let {} = {}\n", k, uni_literal(val)));
                }
                return Ok(sb);
            }
            Ok(format!("let data = {}\n", uni_literal(&v)))
        }
        "csv" => {
            let records = parse_csv(src)?;
            if records.is_empty() {
                return Ok("let rows = []\n".to_string());
            }
            let cols = &records[0];
            let mut sb = String::from("let rows = [\n");
            for rec in &records[1..] {
                let parts: Vec<String> = cols
                    .iter()
                    .enumerate()
                    .map(|(i, c)| {
                        let val = rec.get(i).map(|s| s.as_str()).unwrap_or("");
                        match go_parse_float(val) {
                            Ok(f) => format!("{}: {}", go_quote(c), stringify(&Value::Num(f))),
                            Err(()) => {
                                format!("{}: {}", go_quote(c), go_quote(val))
                            }
                        }
                    })
                    .collect();
                sb.push_str(&format!("  {{{}}},\n", parts.join(", ")));
            }
            sb.push_str("]\n");
            Ok(sb)
        }
        "yaml" | "yml" => crate::reverse::parse_yaml(src),
        "toml" => crate::reverse::parse_toml(src),
        "python" | "py" | "javascript" | "js" | "typescript" | "ts" | "go" | "golang" | "ruby"
        | "rb" | "php" | "rust" | "rs" | "java" | "csharp" | "cs" | "c#" | "kotlin" | "kt"
        | "swift" | "c" | "cpp" | "c++" | "cxx" => crate::reverse_lang::from_language(format, src),
        _ => Err(format!(
            "逆変換未対応の形式です: {}（対応: json, csv, yaml, toml, 全13言語の部分集合）",
            format
        )),
    }
}
