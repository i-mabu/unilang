// 📌 字句解析

// 💡 トークン（kind は num/str/ident/kw/sym/eof）
#[derive(Clone, Debug, PartialEq)]
pub struct Token {
    pub kind: String,
    pub text: String,
    pub num: f64,
    pub line: usize,
}

// 💡 キーワード一覧
const KEYWORDS: &[&str] = &[
    "let", "if", "else", "while", "for", "in", "fn", "return", "break", "continue", "true",
    "false", "null", "class", "this", "try", "catch", "throw", "async", "await", "extends",
    "super", "static", "private", "public", "switch", "case", "default", "match", "when",
    "finally", "lambda", "struct",
];

// 💡 Go の %q（rune 用）に合わせた引用形式にする
fn quote_rune(c: char) -> String {
    match c {
        '\n' => "'\\n'".to_string(),
        '\t' => "'\\t'".to_string(),
        '\r' => "'\\r'".to_string(),
        '\'' => "'\\''".to_string(),
        '\\' => "'\\\\'".to_string(),
        _ if c.is_control() => {
            let n = c as u32;
            if n < 0x80 {
                format!("'\\x{:02x}'", n)
            } else if n <= 0xffff {
                format!("'\\u{:04x}'", n)
            } else {
                format!("'\\U{:08x}'", n)
            }
        }
        _ => format!("'{}'", c),
    }
}

// 💡 ソースをトークン列へ変換する（末尾に eof を付ける）
pub fn lex(src: &str) -> Result<Vec<Token>, String> {
    let mut toks: Vec<Token> = Vec::new();
    let mut line: usize = 1;
    let mut i: usize = 0;
    let r: Vec<char> = src.chars().collect();
    while i < r.len() {
        let c = r[i];
        if c == '\n' {
            line += 1;
            i += 1;
            continue;
        }
        if c.is_whitespace() {
            i += 1;
            continue;
        }
        if c == '#' || (c == '/' && i + 1 < r.len() && r[i + 1] == '/') {
            while i < r.len() && r[i] != '\n' {
                i += 1;
            }
            continue;
        }
        if c.is_numeric() {
            let start = i;
            while i < r.len() && (r[i].is_numeric() || r[i] == '.') {
                i += 1;
            }
            let text: String = r[start..i].iter().collect();
            let v: f64 = match text.parse() {
                Ok(v) => v,
                Err(_) => {
                    return Err(format!("{}行目: 数値が不正です: {}", line, text));
                }
            };
            toks.push(Token {
                kind: "num".to_string(),
                text,
                num: v,
                line,
            });
            continue;
        }
        if c == '"' || c == '\'' {
            let quote = c;
            i += 1;
            let mut sb = String::new();
            while i < r.len() && r[i] != quote {
                if r[i] == '\\' && i + 1 < r.len() {
                    i += 1;
                    match r[i] {
                        'n' => sb.push('\n'),
                        't' => sb.push('\t'),
                        _ => sb.push(r[i]),
                    }
                    i += 1;
                    continue;
                }
                sb.push(r[i]);
                i += 1;
            }
            if i >= r.len() {
                return Err(format!("{}行目: 文字列が閉じていません", line));
            }
            i += 1;
            toks.push(Token {
                kind: "str".to_string(),
                text: sb,
                num: 0.0,
                line,
            });
            continue;
        }
        if c.is_alphabetic() || c == '_' {
            let start = i;
            while i < r.len() && (r[i].is_alphabetic() || r[i].is_numeric() || r[i] == '_') {
                i += 1;
            }
            let text: String = r[start..i].iter().collect();
            let kind = if KEYWORDS.contains(&text.as_str()) {
                "kw"
            } else {
                "ident"
            };
            toks.push(Token {
                kind: kind.to_string(),
                text,
                num: 0.0,
                line,
            });
            continue;
        }
        let two: String = if i + 1 < r.len() {
            r[i..i + 2].iter().collect()
        } else {
            String::new()
        };
        if two == "==" || two == "!=" || two == "<=" || two == ">=" || two == "&&" || two == "||" || two == "=>"
        {
            toks.push(Token {
                kind: "sym".to_string(),
                text: two,
                num: 0.0,
                line,
            });
            i += 2;
            continue;
        }
        if "+-*/%<>=!(){}[],:;.".contains(c) {
            toks.push(Token {
                kind: "sym".to_string(),
                text: c.to_string(),
                num: 0.0,
                line,
            });
            i += 1;
            continue;
        }
        return Err(format!("{}行目: 不明な文字 {}", line, quote_rune(c)));
    }
    toks.push(Token {
        kind: "eof".to_string(),
        text: String::new(),
        num: 0.0,
        line,
    });
    Ok(toks)
}
