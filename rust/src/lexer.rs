// 📌 字句解析

// 💡 トークン（kind は num/str/ident/kw/sym/eof）
#[derive(Clone, Debug, PartialEq)]
pub struct Token {
    pub kind: &'static str,
    pub text: String,
    pub num: f64,
    pub line: usize,
}

// 💡 キーワード判定（線形探索を避け match で高速に判定する）
#[inline]
fn is_keyword(s: &str) -> bool {
    matches!(
        s,
        "let"
            | "if"
            | "else"
            | "while"
            | "for"
            | "in"
            | "fn"
            | "return"
            | "break"
            | "continue"
            | "true"
            | "false"
            | "null"
            | "class"
            | "this"
            | "try"
            | "catch"
            | "throw"
            | "async"
            | "await"
            | "extends"
            | "super"
            | "static"
            | "private"
            | "public"
            | "switch"
            | "case"
            | "default"
            | "match"
            | "when"
            | "finally"
            | "lambda"
            | "struct"
    )
}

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

#[inline]
fn next_char(src: &str, i: usize) -> (char, usize) {
    let b = src.as_bytes()[i];
    if b < 0x80 {
        (b as char, 1)
    } else {
        let c = src[i..].chars().next().unwrap();
        (c, c.len_utf8())
    }
}

// 💡 ソースをトークン列へ変換する（末尾に eof を付ける）
pub fn lex(src: &str) -> Result<Vec<Token>, String> {
    let bytes = src.as_bytes();
    let len = bytes.len();
    let mut toks: Vec<Token> = Vec::with_capacity(len / 4 + 1);
    let mut line: usize = 1;
    let mut i: usize = 0;
    while i < len {
        let b = bytes[i];
        if b == b'\n' {
            line += 1;
            i += 1;
            continue;
        }
        if b == b' ' || b == b'\t' || b == b'\r' {
            i += 1;
            continue;
        }
        if b >= 0x80 {
            let (c, clen) = next_char(src, i);
            if c.is_whitespace() {
                i += clen;
                continue;
            }
            if c.is_numeric() {
                let start = i;
                i += clen;
                while i < len {
                    let nb = bytes[i];
                    if nb < 0x80 {
                        if nb.is_ascii_digit() || nb == b'.' {
                            i += 1;
                        } else {
                            break;
                        }
                    } else {
                        let (nc, nlen) = next_char(src, i);
                        if nc.is_numeric() {
                            i += nlen;
                        } else {
                            break;
                        }
                    }
                }
                let text = src[start..i].to_string();
                let v: f64 = match text.parse() {
                    Ok(v) => v,
                    Err(_) => {
                        return Err(format!("{}行目: 数値が不正です: {}", line, text));
                    }
                };
                toks.push(Token {
                    kind: "num",
                    text,
                    num: v,
                    line,
                });
                continue;
            }
            if c.is_alphabetic() {
                let start = i;
                i += clen;
                while i < len {
                    let nb = bytes[i];
                    if nb < 0x80 {
                        if nb.is_ascii_alphanumeric() || nb == b'_' {
                            i += 1;
                        } else {
                            break;
                        }
                    } else {
                        let (nc, nlen) = next_char(src, i);
                        if nc.is_alphabetic() || nc.is_numeric() {
                            i += nlen;
                        } else {
                            break;
                        }
                    }
                }
                let text = src[start..i].to_string();
                let kind = if is_keyword(&text) { "kw" } else { "ident" };
                toks.push(Token {
                    kind,
                    text,
                    num: 0.0,
                    line,
                });
                continue;
            }
            return Err(format!("{}行目: 不明な文字 {}", line, quote_rune(c)));
        }
        if b.is_ascii_whitespace() {
            i += 1;
            continue;
        }
        if b == b'#' || (b == b'/' && i + 1 < len && bytes[i + 1] == b'/') {
            while i < len && bytes[i] != b'\n' {
                i += 1;
            }
            continue;
        }
        if b.is_ascii_digit() {
            let start = i;
            i += 1;
            while i < len {
                let nb = bytes[i];
                if nb < 0x80 {
                    if nb.is_ascii_digit() || nb == b'.' {
                        i += 1;
                    } else {
                        break;
                    }
                } else {
                    let (nc, nlen) = next_char(src, i);
                    if nc.is_numeric() {
                        i += nlen;
                    } else {
                        break;
                    }
                }
            }
            let text = src[start..i].to_string();
            let v: f64 = match text.parse() {
                Ok(v) => v,
                Err(_) => {
                    return Err(format!("{}行目: 数値が不正です: {}", line, text));
                }
            };
            toks.push(Token {
                kind: "num",
                text,
                num: v,
                line,
            });
            continue;
        }
        if b == b'"' || b == b'\'' {
            let quote = b;
            i += 1;
            let mut sb = String::new();
            let mut seg_start = i;
            while i < len && bytes[i] != quote {
                if bytes[i] == b'\\' && i + 1 < len {
                    sb.push_str(&src[seg_start..i]);
                    i += 1;
                    let (esc, elen) = next_char(src, i);
                    match esc {
                        'n' => sb.push('\n'),
                        't' => sb.push('\t'),
                        _ => sb.push(esc),
                    }
                    i += elen;
                    seg_start = i;
                    continue;
                }
                i += 1;
            }
            if i >= len {
                return Err(format!("{}行目: 文字列が閉じていません", line));
            }
            sb.push_str(&src[seg_start..i]);
            i += 1;
            toks.push(Token {
                kind: "str",
                text: sb,
                num: 0.0,
                line,
            });
            continue;
        }
        if b.is_ascii_alphabetic() || b == b'_' {
            let start = i;
            i += 1;
            while i < len {
                let nb = bytes[i];
                if nb < 0x80 {
                    if nb.is_ascii_alphanumeric() || nb == b'_' {
                        i += 1;
                    } else {
                        break;
                    }
                } else {
                    let (nc, nlen) = next_char(src, i);
                    if nc.is_alphabetic() || nc.is_numeric() {
                        i += nlen;
                    } else {
                        break;
                    }
                }
            }
            let slice = &src[start..i];
            let kind = if is_keyword(slice) { "kw" } else { "ident" };
            toks.push(Token {
                kind,
                text: slice.to_string(),
                num: 0.0,
                line,
            });
            continue;
        }
        if i + 1 < len {
            let two = &bytes[i..i + 2];
            let sym2 = match two {
                b"==" => Some("=="),
                b"!=" => Some("!="),
                b"<=" => Some("<="),
                b">=" => Some(">="),
                b"&&" => Some("&&"),
                b"||" => Some("||"),
                b"=>" => Some("=>"),
                _ => None,
            };
            if let Some(s) = sym2 {
                toks.push(Token {
                    kind: "sym",
                    text: s.to_string(),
                    num: 0.0,
                    line,
                });
                i += 2;
                continue;
            }
        }
        if matches!(
            b,
            b'+' | b'-'
                | b'*'
                | b'/'
                | b'%'
                | b'<'
                | b'>'
                | b'='
                | b'!'
                | b'('
                | b')'
                | b'{'
                | b'}'
                | b'['
                | b']'
                | b','
                | b':'
                | b';'
                | b'.'
        ) {
            toks.push(Token {
                kind: "sym",
                text: src[i..i + 1].to_string(),
                num: 0.0,
                line,
            });
            i += 1;
            continue;
        }
        return Err(format!(
            "{}行目: 不明な文字 {}",
            line,
            quote_rune(b as char)
        ));
    }
    toks.push(Token {
        kind: "eof",
        text: String::new(),
        num: 0.0,
        line,
    });
    Ok(toks)
}
