// 📌 各言語→UniLang 逆変換（第四段階: TypeScript/Ruby/PHP/Rust/Java/C#/Kotlin/Swift/C/C++）
// 💡 対応範囲は UniLang コア（変数・制御・関数・クラス・例外・print相当・真偽/null・複合代入）に収まる部分集合のみで、範囲外は明示エラーで停止する。
// 💡 生成コードの逆変換も対象とし、Rust/Java/C#/Kotlin/Swift/C/C++ ではランタイム前置部を読み飛ばし、ヘルパー呼び出しやディスパッチ表から元の式・メソッド呼び出しを復元する。

use std::collections::HashMap;

// 📌 共通ヘルパー

// 💡 Go の regexp（RE2）の文字クラスは ASCII 限定のため、Rust regex へ寄せる
fn convert_pattern(pat: &str) -> String {
    let mut out = String::new();
    let mut chars = pat.chars().peekable();
    let mut in_class = false;
    while let Some(c) = chars.next() {
        match c {
            '\\' => {
                let n = chars.next().unwrap_or('\\');
                match n {
                    'w' if in_class => out.push_str("0-9A-Za-z_"),
                    'w' => out.push_str("[0-9A-Za-z_]"),
                    'W' if in_class => out.push_str("^0-9A-Za-z_"),
                    'W' => out.push_str("[^0-9A-Za-z_]"),
                    'd' if in_class => out.push_str("0-9"),
                    'd' => out.push_str("[0-9]"),
                    'D' if in_class => out.push_str("^0-9"),
                    'D' => out.push_str("[^0-9]"),
                    's' if in_class => out.push_str("\\t\\n\\f\\r "),
                    's' => out.push_str("[\\t\\n\\f\\r ]"),
                    'S' if in_class => out.push_str("^\\t\\n\\f\\r "),
                    'S' => out.push_str("[^\\t\\n\\f\\r ]"),
                    'b' if !in_class => out.push_str("(?-u:\\b)"),
                    'B' if !in_class => out.push_str("(?-u:\\B)"),
                    _ => {
                        out.push('\\');
                        out.push(n);
                    }
                }
            }
            '[' => {
                in_class = true;
                out.push(c);
            }
            ']' => {
                in_class = false;
                out.push(c);
            }
            _ => out.push(c),
        }
    }
    out
}

// 💡 コンパイル済み正規表現のキャッシュ
fn with_re<R>(pat: &str, f: impl FnOnce(&regex::Regex) -> R) -> R {
    thread_local! {
        static CACHE: std::cell::RefCell<HashMap<String, regex::Regex>> =
            std::cell::RefCell::new(HashMap::new());
    }
    CACHE.with(|cache| {
        let mut cache = cache.borrow_mut();
        if let Some(re) = cache.get(pat) {
            return f(re);
        }
        let re = regex::Regex::new(&convert_pattern(pat))
            .unwrap_or_else(|e| panic!("正規表現が不正です: {}: {}", pat, e));
        let entry = cache.entry(pat.to_string()).or_insert(re);
        f(entry)
    })
}

// 💡 Go の MatchString 相当
fn re_match(pat: &str, s: &str) -> bool {
    with_re(pat, |re| re.is_match(s))
}

// 💡 Go の FindStringSubmatch 相当（不一致は空ベクタ、未参加グループは空文字列）
fn re_captures(pat: &str, s: &str) -> Vec<String> {
    with_re(pat, |re| match re.captures(s) {
        Some(caps) => {
            let mut out = Vec::with_capacity(caps.len());
            for i in 0..caps.len() {
                out.push(
                    caps.get(i)
                        .map(|m| m.as_str().to_string())
                        .unwrap_or_default(),
                );
            }
            out
        }
        None => Vec::new(),
    })
}

// 💡 Go の FindStringSubmatchIndex 相当
fn re_captures_index(pat: &str, s: &str) -> Vec<i64> {
    with_re(pat, |re| match re.captures(s) {
        Some(caps) => {
            let mut out = Vec::with_capacity(caps.len() * 2);
            for i in 0..caps.len() {
                match caps.get(i) {
                    Some(m) => {
                        out.push(m.start() as i64);
                        out.push(m.end() as i64);
                    }
                    None => {
                        out.push(-1);
                        out.push(-1);
                    }
                }
            }
            out
        }
        None => Vec::new(),
    })
}

// 💡 Go の ReplaceAllString 相当（$1 等の展開は regex クレートに委ねる）
fn re_replace_all(pat: &str, s: &str, repl: &str) -> String {
    with_re(pat, |re| re.replace_all(s, repl).into_owned())
}

// 💡 Go の ReplaceAllStringFunc 相当
fn re_replace_all_func(pat: &str, s: &str, f: &impl Fn(&str) -> String) -> String {
    // 💡 コールバック内で別の re_* を呼ぶ再入に備え、borrow を外してから置換する
    let re = with_re(pat, |re| re.clone());
    re.replace_all(s, |caps: &regex::Captures<'_>| f(&caps[0]))
        .into_owned()
}

// 💡 単語境界付き正規表現を作る
fn word_re(word: &str) -> String {
    format!("\\b{}\\b", regex::escape(word))
}

// 💡 バイト位置での部分文字列（Go の s[a:b] 相当）
fn slice_str(s: &str, a: i64, b: i64) -> String {
    s[a as usize..b as usize].to_string()
}

// 💡 バイト位置からの部分文字列（Go の s[a:] 相当）
fn slice_from(s: &str, a: i64) -> String {
    s[a as usize..].to_string()
}

// 💡 バイト位置までの部分文字列（Go の s[:b] 相当）
fn slice_to(s: &str, b: i64) -> String {
    s[..b as usize].to_string()
}

// 💡 バイト取得（Go の s[i] 相当）
fn byte_at(s: &str, i: i64) -> u8 {
    s.as_bytes()[i as usize]
}

// 💡 Go の strings.TrimSpace 相当
fn trim_space(s: &str) -> String {
    s.trim().to_string()
}

// 💡 Go の strings.TrimPrefix 相当
fn trim_prefix(s: &str, prefix: &str) -> String {
    s.strip_prefix(prefix).unwrap_or(s).to_string()
}

// 💡 Go の strings.TrimSuffix 相当
fn trim_suffix(s: &str, suffix: &str) -> String {
    s.strip_suffix(suffix).unwrap_or(s).to_string()
}

// 💡 Go の strings.TrimRight 相当
fn trim_right_chars(s: &str, cutset: &str) -> String {
    s.trim_end_matches(|c| cutset.contains(c)).to_string()
}

// 💡 Go の strings.ContainsAny 相当
fn contains_any(s: &str, chars: &str) -> bool {
    s.chars().any(|c| chars.contains(c))
}

// 💡 Go の strings.Index 相当（バイト位置、無ければ -1）
fn index_str(s: &str, sub: &str) -> i64 {
    s.find(sub).map(|i| i as i64).unwrap_or(-1)
}

// 💡 Go の strings.IndexAny 相当
fn index_any(s: &str, chars: &str) -> i64 {
    for (i, c) in s.char_indices() {
        if chars.contains(c) {
            return i as i64;
        }
    }
    -1
}

// 💡 Go の strings.ReplaceAll 相当
fn replace_all_str(s: &str, old: &str, new: &str) -> String {
    if old.is_empty() {
        return s.to_string();
    }
    s.replace(old, new)
}

// 💡 Go の strings.Replace 相当
fn replace_n_str(s: &str, old: &str, new: &str, n: i64) -> String {
    if n < 0 {
        return replace_all_str(s, old, new);
    }
    s.replacen(old, new, n as usize)
}

// 💡 Go の strings.Split 相当
fn split_str(s: &str, sep: &str) -> Vec<String> {
    if sep.is_empty() {
        return s.chars().map(|c| c.to_string()).collect();
    }
    s.split(sep).map(|p| p.to_string()).collect()
}

// 💡 Go の strings.SplitN 相当
fn split_n_str(s: &str, sep: &str, n: i64) -> Vec<String> {
    if n <= 0 {
        return Vec::new();
    }
    s.splitn(n as usize, sep).map(|p| p.to_string()).collect()
}

// 💡 Go の strings.Fields 相当
fn fields_str(s: &str) -> Vec<String> {
    s.split_whitespace().map(|p| p.to_string()).collect()
}

// 💡 Go の strconv.Quote 相当
fn go_quote(s: &str) -> String {
    let mut out = String::from("\"");
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 || (c as u32) == 0x7f => {
                out.push_str(&format!("\\x{:02x}", c as u32));
            }
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

// 💡 Go の strconv.Unquote 相当
fn go_unquote(s: &str) -> Result<String, String> {
    let bytes = s.as_bytes();
    if bytes.len() < 2 {
        return Err("引用符がありません".to_string());
    }
    let quote = bytes[0];
    if quote == b'`' {
        if bytes[bytes.len() - 1] != b'`' {
            return Err("引用符が閉じていません".to_string());
        }
        return Ok(s[1..s.len() - 1].replace("\r", ""));
    }
    if quote != b'"' && quote != b'\'' {
        return Err("引用符がありません".to_string());
    }
    if bytes[bytes.len() - 1] != quote {
        return Err("引用符が閉じていません".to_string());
    }
    let inner = &s[1..s.len() - 1];
    let mut out = String::new();
    let mut chars = inner.chars();
    while let Some(c) = chars.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        let n = chars
            .next()
            .ok_or_else(|| "エスケープが不完全です".to_string())?;
        match n {
            'n' => out.push('\n'),
            't' => out.push('\t'),
            'r' => out.push('\r'),
            '\\' => out.push('\\'),
            '"' => out.push('"'),
            '\'' => out.push('\''),
            'a' => out.push('\u{7}'),
            'b' => out.push('\u{8}'),
            'f' => out.push('\u{c}'),
            'v' => out.push('\u{b}'),
            'x' => {
                let hex: String = chars.by_ref().take(2).collect();
                let v = u32::from_str_radix(&hex, 16)
                    .map_err(|_| "16進エスケープが不正です".to_string())?;
                out.push(char::from_u32(v).unwrap_or('\u{fffd}'));
            }
            'u' => {
                let hex: String = chars.by_ref().take(4).collect();
                let v = u32::from_str_radix(&hex, 16)
                    .map_err(|_| "Unicodeエスケープが不正です".to_string())?;
                out.push(char::from_u32(v).unwrap_or('\u{fffd}'));
            }
            'U' => {
                let hex: String = chars.by_ref().take(8).collect();
                let v = u32::from_str_radix(&hex, 16)
                    .map_err(|_| "Unicodeエスケープが不正です".to_string())?;
                out.push(char::from_u32(v).unwrap_or('\u{fffd}'));
            }
            _ => return Err("不明なエスケープです".to_string()),
        }
    }
    Ok(out)
}

// 💡 Go の strconv.ParseInt 相当
fn parse_int_radix(s: &str, base: i64) -> Result<i64, String> {
    let (sign, digits) = if let Some(rest) = s.strip_prefix('-') {
        (-1i64, rest)
    } else if let Some(rest) = s.strip_prefix('+') {
        (1i64, rest)
    } else {
        (1i64, s)
    };
    i64::from_str_radix(digits, base as u32)
        .map(|v| sign * v)
        .map_err(|e| e.to_string())
}

// 💡 Go の strconv.Atoi 相当
fn atoi(s: &str) -> Result<i64, String> {
    s.parse::<i64>().map_err(|e| e.to_string())
}

// 💡 Go の strconv.ParseFloat 相当
fn parse_float(s: &str) -> Result<f64, String> {
    s.parse::<f64>().map_err(|e| e.to_string())
}

// 💡 Go の strconv.FormatFloat(v, 'f', -1, 64) 相当
fn format_float_f(v: f64) -> String {
    if v == v.trunc() && v.abs() < 1e15 {
        return format!("{}", v as i64);
    }
    let s = format!("{}", v);
    s
}

// 💡 Result を Go の (値, error) 形式へ分ける
fn split_result<T: Default>(r: Result<T, String>) -> (T, Option<String>) {
    match r {
        Ok(v) => (v, None),
        Err(e) => (T::default(), Some(e)),
    }
}

// 💡 Result を Go の (値, 値, error) 形式へ分ける
fn split_result2<A: Default, B: Default>(r: Result<(A, B), String>) -> (A, B, Option<String>) {
    match r {
        Ok((a, b)) => (a, b, None),
        Err(e) => (A::default(), B::default(), Some(e)),
    }
}

// 💡 Result を Go の error 形式へ分ける
fn split_unit(r: Result<(), String>) -> Option<String> {
    r.err()
}

// 💡 補間分割時にリテラル部分のエスケープを戻す
fn unescape_basic(s: &str) -> String {
    // 💡 Go の strings.NewReplacer と同じく左から一度だけ置換する
    let pairs: [(&str, &str); 5] = [
        ("\\n", "\n"),
        ("\\t", "\t"),
        ("\\\"", "\""),
        ("\\\\", "\\"),
        ("\\$", "$"),
    ];
    let mut out = String::new();
    let mut rest = s;
    while !rest.is_empty() {
        let mut matched = false;
        for (old, new) in pairs {
            if let Some(tail) = rest.strip_prefix(old) {
                out.push_str(new);
                rest = tail;
                matched = true;
                break;
            }
        }
        if !matched {
            let c = rest.chars().next().unwrap();
            out.push(c);
            rest = &rest[c.len_utf8()..];
        }
    }
    out
}

// 💡 次の意味のある行番号を返す
fn next_meaningful(trimmed: &[String], i: i64) -> i64 {
    let mut j = i + 1;
    while (j as usize) < trimmed.len() {
        if !trimmed[j as usize].is_empty() {
            return j;
        }
        j += 1;
    }
    -1
}

#[derive(Clone, Default)]
struct RevClass {
    name: String,
    depth_before: i64,
}

#[derive(Clone, Default)]
struct RevScope {
    depth_before: i64,
    names: HashMap<String, bool>,
    class_name: String,
}

#[derive(Clone, Default)]
struct RevLoop {
    depth_before: i64,
    inc: String,
}

#[derive(Clone, Default)]
struct RevSwitch {
    depth_before: i64,
    started: bool,
}

#[derive(Clone, Default)]
struct FnHeader {
    name: String,
    params: String,
    type_params: String,
    async_: bool,
    rest: String,
    single_expr: String,
    inject: String,
    is_static: bool,
}

struct RevCtx {
    lang: String,
    src: String,
    generated: bool,
    out: Vec<String>,
    depth: i64,
    declared: HashMap<String, bool>,
    var_class: HashMap<String, String>,
    dispatch: HashMap<String, String>,
    dispatch_by_method: HashMap<String, Vec<String>>,
    class_stack: Vec<RevClass>,
    class_fields: HashMap<String, HashMap<String, bool>>,
    class_methods: HashMap<String, HashMap<String, bool>>,
    fn_scopes: Vec<RevScope>,
    loops: Vec<RevLoop>,
    switches: Vec<RevSwitch>,
    static_inits: HashMap<String, String>,
    static_init_skip: HashMap<i64, bool>,
    static_fields: HashMap<String, String>,
    static_vars: HashMap<String, bool>,
    static_var_emitted: HashMap<String, bool>,
    cur_fn: String,
    ruby_class_out_idx: usize,
    ruby_inserted: HashMap<usize, usize>,
    skip_lines: HashMap<i64, bool>,
    // 💡 >=0 の間、この深さ以下へ戻るまで読み飛ばす
    skip_depth: i64,
    in_for_iter: bool,
    line_no: i64,
}

impl RevCtx {
    // 💡 行番号付きエラーメッセージを作る
    fn errf(&self, msg: String) -> String {
        format!("{}逆変換: {}行目: {}", self.lang, self.line_no, msg)
    }
}

// 💡 変換コンテキストを作る
fn new_rev_ctx(lang: &str, src: &str) -> RevCtx {
    RevCtx {
        lang: lang.to_string(),
        src: src.to_string(),
        generated: detect_generated(lang, src),
        out: Vec::new(),
        depth: 0,
        declared: HashMap::new(),
        var_class: HashMap::new(),
        dispatch: HashMap::new(),
        dispatch_by_method: HashMap::new(),
        class_stack: Vec::new(),
        class_fields: HashMap::new(),
        class_methods: HashMap::new(),
        fn_scopes: Vec::new(),
        loops: Vec::new(),
        switches: Vec::new(),
        static_inits: HashMap::new(),
        static_init_skip: HashMap::new(),
        static_fields: HashMap::new(),
        static_vars: HashMap::new(),
        static_var_emitted: HashMap::new(),
        cur_fn: String::new(),
        ruby_class_out_idx: 0,
        ruby_inserted: HashMap::new(),
        skip_lines: HashMap::new(),
        skip_depth: -1,
        in_for_iter: false,
        line_no: 0,
    }
}

const IDENT_RE: &str = "^[A-Za-z_]\\w*$";
const METHOD_CALL_RE: &str = "\\.(\\w+)\\s*\\(";
const PROPERTY_CALL_RE: &str = "\\.(to_s|to_i)\\b";
const HEX_NUM_RE: &str = "\\b0[xX]([0-9a-fA-F_]+)\\b";
const BIN_NUM_RE: &str = "\\b0[bB]([01_]+)\\b";
const EXP_NUM_RE: &str = "\\b(\\d+(?:\\.\\d+)?)[eE]([+-]?\\d+)\\b";
const SUFFIX_NUM_RE: &str = "\\b(\\d+(?:\\.\\d+)?)(?:f|F|l|L|u|U|ul|UL|ll|LL)\\b";
const UNDER_NUM_RE: &str = "\\b(\\d[\\d_]*\\d|\\d)_(\\d)";
const DISPATCH_RE: &str = "\"(\\w+)\\.(\\w+)\"\\s*(?:=>|->|:|\\)\\s*return).*?(\\w+)\\(obj";
const DISPATCH_C_RE: &str =
    "strcmp\\(cls, \"(\\w+)\"\\) == 0 && strcmp\\(name, \"(\\w+)\"\\) == 0\\) return (\\w+)\\(obj";
const TYPE_DECL_RE: &str = "^(?:final\\s+|const\\s+|static\\s+|unsigned\\s+|signed\\s+|long\\s+|short\\s+)*(int|long|double|float|boolean|bool|char|byte|short|String|string|object|Object|var|auto|dynamic|size_t|void|std::string|std::vector<[^>]*>|std::map<[^>]*>|std::unordered_map<[^>]*>|List<[^>]*>|Map<[^>]*>|Dictionary<[^>]*>|HashMap<[^>]*>|ArrayList<[^>]*>|vector<[^>]*>|map<[^>]*>|[A-Z]\\w*(?:<[^>]*>)?)(?:\\[\\])?\\s+(\\w+)(\\[\\d*\\])?\\s*(?:=\\s*(.+))?$";
const COMPOUND_ASSIGN_RE: &str = "^(.+?)\\s*(\\+|-|\\*|/|%|\\.)=\\s*(.+)$";
const PLAIN_ASSIGN_RE: &str = "^(.+?)\\s*=([^=].*)$";
const INC_DEC_RE: &str = "^(\\$?\\w+(?:\\.\\w+|->\\w+|\\[[^\\]]*\\])?)\\s*(\\+\\+|--)$";
const PRE_INC_DEC_RE: &str = "^(\\+\\+|--)\\s*(\\$?\\w+(?:\\.\\w+|->\\w+|\\[[^\\]]*\\])?)$";
const PUSH_STMT_RE: &str = "^(.+)\\.(push|add|append|push_back)\\s*\\((.*)\\)$";
const TARGET_RE: &str = "^(?:this|super|\\w+)(?:\\.\\w+|\\[[^\\]]*\\])*$";
const UNSUPPORTED_STMT_RE: &str = "^(goto|enum|protocol|extension|union|typedef|template|defer|guard|yield|synchronized|namespace|companion|sealed|abstract\\s+class|data\\s+class|record|event|delegate|operator|friend|asm|volatile|register|extern)\\b";
const DIRECTIVE_RES: &[&str] = &[
    "^#(include|pragma|define|undef|ifdef|ifndef|endif|else|error)\\b",
    "^(using|import|package)\\s+[\\w.*]+;?$",
    "^using\\s+namespace\\s+\\w+;?$",
    "^declare\\s*\\(.*\\);?$",
    "^<\\?php$",
    "^\\?>$",
    "^(public|private|protected):$",
    "^@\\w+(\\(.*\\))?$",
    "^#\\[.*\\]$",
];

// 💡 classRes の言語別正規表現
fn class_re(lang: &str) -> Option<&'static str> {
    match lang {
        "typescript" => Some("^(?:export\\s+|abstract\\s+|declare\\s+)*class\\s+(\\w+)(<[^>]*>)?(?:\\s+extends\\s+(\\w+)(?:<[^>]*>)?)?(?:\\s+implements\\s+[\\w,\\s<>]+)?\\s*\\{(.*)$"),
        "java" => Some("^(?:public\\s+|private\\s+|protected\\s+|final\\s+|abstract\\s+|static\\s+)*class\\s+(\\w+)(<[^>]*>)?(?:\\s+extends\\s+(\\w+)(?:<[^>]*>)?)?(?:\\s+implements\\s+[\\w,\\s<>]+)?\\s*\\{(.*)$"),
        "csharp" => Some("^(?:public\\s+|private\\s+|internal\\s+|sealed\\s+|abstract\\s+|static\\s+|partial\\s+)*class\\s+(\\w+)(<[^>]*>)?(?:\\s*:\\s*([\\w<>, ]+))?\\s*\\{(.*)$"),
        "kotlin" => Some("^(?:open\\s+|abstract\\s+|final\\s+|internal\\s+|public\\s+|private\\s+)*class\\s+(\\w+)(<[^>]*>)?\\s*(\\(([^)]*)\\))?\\s*(?::\\s*(\\w+)(?:<[^>]*>)?\\s*(\\(([^)]*)\\))?)?\\s*(\\{(.*))?$"),
        "swift" => Some("^(?:final\\s+|public\\s+|private\\s+|internal\\s+|open\\s+)*class\\s+(\\w+)(<[^>]*>)?(?:\\s*:\\s*([\\w,\\s]+))?\\s*\\{(.*)$"),
        "php" => Some("^(?:abstract\\s+|final\\s+)*class\\s+(\\w+)(?:\\s+extends\\s+(\\w+))?(?:\\s+implements\\s+[\\w,\\s]+)?\\s*\\{(.*)$"),
        "cpp" => Some("^class\\s+(\\w+)(?:\\s*:\\s*(?:public|private|protected)\\s+(\\w+))?\\s*\\{(.*)$"),
        _ => None,
    }
}

// 💡 mainRes の言語別正規表現
fn main_re(lang: &str) -> Option<&'static str> {
    match lang {
        "rust" => Some("^fn\\s+main\\s*\\(\\s*\\)\\s*\\{"),
        "java" => Some("^(?:public\\s+)?static\\s+void\\s+main\\s*\\("),
        "csharp" => Some("^(?:public\\s+|private\\s+)?static\\s+(?:void|int|Task)\\s+Main\\s*\\("),
        "kotlin" => Some("^fun\\s+main\\s*\\("),
        "c" => Some("^(?:int|void)\\s+main\\s*\\("),
        "cpp" => Some("^(?:int|void)\\s+main\\s*\\("),
        _ => None,
    }
}

// 💡 生成コードのヘルパー名か調べる
fn helper_names(lang: &str, name: &str) -> bool {
    match lang {
        "rust" => matches!(
            name,
            "s" | "num"
                | "truthy"
                | "printv"
                | "add"
                | "sub"
                | "mul"
                | "div"
                | "modv"
                | "neg"
                | "eq"
                | "ne"
                | "lt"
                | "le"
                | "gt"
                | "ge"
                | "lenv"
                | "rangev"
                | "list"
                | "index"
                | "setindex"
                | "strv"
                | "intv"
                | "pushv"
                | "uni_call_method"
                | "uniCheckType"
                | "uni_type_parts"
                | "uni_actual_type"
                | "uni_type_name_compatible"
                | "uni_as_num"
                | "uni_as_string"
                | "uni_as_bool"
                | "uni_make_task"
                | "uni_task_id"
                | "uni_task_str"
                | "uni_await"
        ),
        "java" => matches!(
            name,
            "s" | "num"
                | "truthy"
                | "printv"
                | "add"
                | "sub"
                | "mul"
                | "div"
                | "modv"
                | "neg"
                | "eq"
                | "ne"
                | "lt"
                | "le"
                | "gt"
                | "ge"
                | "lenv"
                | "rangev"
                | "list"
                | "listOf"
                | "index"
                | "strv"
                | "intv"
                | "pushv"
                | "dictOf"
                | "setindex"
                | "callMethod"
                | "uniAwait"
                | "uniTaskStr"
                | "uniMakeTask"
                | "uniIsTask"
                | "uniTasks"
        ),
        "csharp" => matches!(
            name,
            "S" | "Num"
                | "Truthy"
                | "Print"
                | "Add"
                | "Sub"
                | "Mul"
                | "Div"
                | "Mod"
                | "Neg"
                | "Eq"
                | "Ne"
                | "Lt"
                | "Le"
                | "Gt"
                | "Ge"
                | "Len"
                | "Range"
                | "ListOf"
                | "ListLit"
                | "Index"
                | "Str"
                | "Int"
                | "Push"
                | "DictOf"
                | "SetIndex"
                | "CallMethod"
                | "UniAwait"
                | "UniTaskStr"
        ),
        "php" => matches!(
            name,
            "uni_str"
                | "uni_add"
                | "uni_print"
                | "uni_len"
                | "uniCheckType"
                | "uni_type_parts"
                | "uni_actual_type"
                | "uni_type_name_compatible"
        ),
        "python" | "ruby" => matches!(name, "uni_str" | "uni_add" | "uni_print" | "uni_len"),
        "kotlin" => matches!(
            name,
            "uniStr"
                | "uniNum"
                | "uniTruthy"
                | "uniPrint"
                | "uniAdd"
                | "uniSub"
                | "uniMul"
                | "uniDiv"
                | "uniMod"
                | "uniNeg"
                | "uniEq"
                | "uniNe"
                | "uniLt"
                | "uniLe"
                | "uniGt"
                | "uniGe"
                | "uniLen"
                | "uniRange"
                | "uniList"
                | "uniGet"
                | "uniSet"
                | "uniStrV"
                | "uniInt"
                | "uniPush"
                | "uniCallMethod"
                | "uniAwait"
                | "uniTaskStr"
        ),
        "swift" => matches!(
            name,
            "uniStr"
                | "uniNum"
                | "uniTruthy"
                | "uniPrint"
                | "uniAdd"
                | "uniSub"
                | "uniMul"
                | "uniDiv"
                | "uniMod"
                | "uniNeg"
                | "uniEq"
                | "uniNe"
                | "uniLt"
                | "uniLe"
                | "uniGt"
                | "uniGe"
                | "uniLen"
                | "uniRange"
                | "uniList"
                | "uniGet"
                | "uniSet"
                | "uniStrV"
                | "uniInt"
                | "uniPush"
                | "uniCallMethod"
                | "uniAwait"
                | "uniTaskStr"
        ),
        "c" => matches!(
            name,
            "vmake"
                | "vnull"
                | "vbool"
                | "vnum"
                | "vstr"
                | "vlist"
                | "vdict"
                | "uniToStr"
                | "uniJoin"
                | "uniNum"
                | "uniTruthy"
                | "uniPrint"
                | "uniAdd"
                | "uniSub"
                | "uniMul"
                | "uniDiv"
                | "uniMod"
                | "uniNeg"
                | "uniEq"
                | "uniNe"
                | "uniLt"
                | "uniLe"
                | "uniGt"
                | "uniGe"
                | "uniLen"
                | "uniRange"
                | "uniListLen"
                | "uniIndexNum"
                | "uniGet"
                | "uniSet"
                | "uniStrV"
                | "uniInt"
                | "uniPush"
                | "uniThrow"
                | "uniCallMethod"
                | "uniAwait"
                | "uniTaskStr"
                | "uniMakeTask"
                | "uniIsTask"
                | "uniTasks"
        ),
        "cpp" => matches!(
            name,
            "vnull"
                | "vbool"
                | "vnum"
                | "vstr"
                | "vlist"
                | "vdict"
                | "uniToStr"
                | "uniNum"
                | "uniTruthy"
                | "uniPrint"
                | "uniAdd"
                | "uniSub"
                | "uniMul"
                | "uniDiv"
                | "uniMod"
                | "uniNeg"
                | "uniEq"
                | "uniNe"
                | "uniLt"
                | "uniLe"
                | "uniGt"
                | "uniGe"
                | "uniLen"
                | "uniRange"
                | "uniList"
                | "uniGet"
                | "uniSet"
                | "uniStrV"
                | "uniInt"
                | "uniPush"
                | "uniCallMethod"
        ),
        "typescript" | "javascript" => matches!(
            name,
            "uniTypeParts"
                | "uniTypeNameCompatible"
                | "uniCheckType"
                | "uni_str"
                | "uniActualType"
                | "uniStr"
                | "uniPrint"
                | "uniLen"
                | "uniAdd"
        ),
        "go" => matches!(
            name,
            "uniTypeParts"
                | "uniTypeNameCompatible"
                | "uniCheckType"
                | "uniPrint"
                | "uniStr"
                | "uniNum"
                | "uniTruthy"
                | "uniAdd"
                | "uniSub"
                | "uniMul"
                | "uniDiv"
                | "uniMod"
                | "uniNeg"
                | "uniEq"
                | "uniNe"
                | "uniLt"
                | "uniLe"
                | "uniGt"
                | "uniGe"
                | "uniLen"
                | "uniRange"
                | "uniList"
                | "uniIndex"
                | "uniSetIndex"
                | "uniStrV"
                | "uniInt"
                | "uniPush"
                | "uniDict"
                | "uniCallMethod"
                | "uniAwait"
        ),
        _ => false,
    }
}

// 💡 生成コード検出マーカー
fn generated_markers(lang: &str) -> Vec<String> {
    match lang {
        "rust" => vec!["enum V {".to_string(), "fn printv(".to_string()],
        "java" => vec![
            "static Object printv".to_string(),
            "static String s(Object".to_string(),
        ],
        "csharp" => vec![
            "static object Print(params".to_string(),
            "static string S(object".to_string(),
        ],
        "kotlin" => vec!["fun uniPrint(".to_string()],
        "swift" => vec![
            "func uniPrint(".to_string(),
            "typealias V = Any?".to_string(),
        ],
        "c" => vec![
            "static V uniPrint(".to_string(),
            "typedef struct V".to_string(),
        ],
        "cpp" => vec!["static V uniPrint(".to_string(), "struct V {".to_string()],
        "php" => vec![
            "function uni_str(".to_string(),
            "function uniCheckType(".to_string(),
        ],
        "typescript" => vec![
            "function uniCheckType(".to_string(),
            "function uniStr(".to_string(),
            "function uni_str(".to_string(),
        ],
        "javascript" => vec!["function uniStr(".to_string()],
        "python" => vec!["def uni_str(".to_string()],
        "ruby" => vec!["def uni_str(".to_string()],
        "go" => vec![
            "func uniCheckType(".to_string(),
            "func uniPrint(".to_string(),
        ],
        _ => Vec::new(),
    }
}

// 📌 共通ヘルパー
// 💡 revLines はソースを行に分け、ブロックコメントを空白へ置換する
#[allow(
    unused_mut,
    unused_parens,
    unused_labels,
    unreachable_code,
    unused_assignments
)]
fn rev_lines(mut src: String, mut ruby: bool) -> Vec<String> {
    src = replace_all_str(&src.clone(), "\r\n", "\n");
    let mut lines = split_str(&src.clone(), "\n");
    let mut in_block = false;
    let mut in_ruby_block = false;
    'lp1: for (i, line) in lines.clone().into_iter().enumerate() {
        let i = i as i64;
        let mut line = line;
        if ruby {
            if (trim_space(&line.clone())).starts_with("=begin") {
                in_ruby_block = true;
            }
            if in_ruby_block {
                let __t1 = (i) as usize;
                lines[__t1] = "".to_string();
                if (trim_space(&line.clone())).starts_with("=end") {
                    in_ruby_block = false;
                }
                continue 'lp1;
            }
        }
        let mut sb: Vec<u8> = Vec::new();
        let mut j = 0;
        'lp2: while (j < (line.clone().len() as i64)) {
            if in_block {
                if ((((j + 1) < (line.clone().len() as i64))
                    && (byte_at(&line.clone(), j) == b'*'))
                    && (byte_at(&line.clone(), (j + 1)) == b'/'))
                {
                    in_block = false;
                    j += 2;
                } else {
                    j += 1;
                }
                continue 'lp2;
            }
            let mut c = byte_at(&line.clone(), j);
            if (((c == b'"') || (c == b'\'')) || (c == b'`')) {
                let mut k = (j + 1);
                'lp3: while ((k < (line.clone().len() as i64)) && (byte_at(&line.clone(), k) != c))
                {
                    if (byte_at(&line.clone(), k) == b'\\') {
                        k += 1;
                    }
                    k += 1;
                }
                if (k < (line.clone().len() as i64)) {
                    k += 1;
                }
                sb.extend_from_slice((slice_str(&line.clone(), j, k)).as_bytes());
                j = k;
                continue 'lp2;
            }
            if (((c == b'/') && ((j + 1) < (line.clone().len() as i64)))
                && (byte_at(&line.clone(), (j + 1)) == b'*'))
            {
                in_block = true;
                j += 2;
                continue 'lp2;
            }
            sb.push(c);
            j += 1;
        }
        let __t2 = (i) as usize;
        lines[__t2] = String::from_utf8_lossy(&sb).into_owned();
    }
    return lines.clone();
    Default::default()
}

// 💡 stripLineComment は行コメント（// または #）を文字列外で取り除く
#[allow(
    unused_mut,
    unused_parens,
    unused_labels,
    unreachable_code,
    unused_assignments
)]
fn strip_line_comment(s: &str, mut markers: Vec<String>) -> String {
    let mut i = 0;
    'lp4: loop {
        if !(i < (s.len() as i64)) {
            break;
        }
        let mut c = byte_at(s, i);
        if (((c == b'"') || (c == b'\'')) || (c == b'`')) {
            i += 1;
            'lp5: while ((i < (s.len() as i64)) && (byte_at(s, i) != c)) {
                if (byte_at(s, i) == b'\\') {
                    i += 1;
                }
                i += 1;
            }
            i += 1;
            continue 'lp4;
        }
        'lp6: for m in markers.clone().into_iter() {
            let mut m = m;
            if (slice_from(s, i)).starts_with(&m.clone()) {
                return trim_right_chars(&(slice_to(s, i)), " \t");
            }
        }
        i += 1;
    }
    return s.to_string();
    Default::default()
}

// 💡 braceDelta は文字列外の { } の差分を返す
#[allow(
    unused_mut,
    unused_parens,
    unused_labels,
    unreachable_code,
    unused_assignments
)]
fn brace_delta(s: &str) -> i64 {
    let mut d = 0;
    let mut i = 0;
    'lp7: loop {
        if !(i < (s.len() as i64)) {
            break;
        }
        let mut c = byte_at(s, i);
        if (((c == b'"') || (c == b'\'')) || (c == b'`')) {
            i += 1;
            'lp8: while ((i < (s.len() as i64)) && (byte_at(s, i) != c)) {
                if (byte_at(s, i) == b'\\') {
                    i += 1;
                }
                i += 1;
            }
            i += 1;
            continue 'lp7;
        }
        if (c == b'{') {
            d += 1;
        }
        if (c == b'}') {
            d -= 1;
        }
        i += 1;
    }
    return d;
    Default::default()
}

// 💡 splitTop は括弧・文字列を考慮して区切り文字で分ける
#[allow(
    unused_mut,
    unused_parens,
    unused_labels,
    unreachable_code,
    unused_assignments
)]
fn split_top(s: &str, mut sep: u8) -> Vec<String> {
    let mut parts: Vec<String> = Vec::new();
    let mut depth = 0;
    let mut start = 0;
    let mut i = 0;
    'lp9: loop {
        if !(i < (s.len() as i64)) {
            break;
        }
        let mut c = byte_at(s, i);
        if (((c == b'"') || (c == b'\'')) || (c == b'`')) {
            i += 1;
            'lp10: while ((i < (s.len() as i64)) && (byte_at(s, i) != c)) {
                if (byte_at(s, i) == b'\\') {
                    i += 1;
                }
                i += 1;
            }
            i += 1;
            continue 'lp9;
        }
        'sw11: {
            match c {
                b'(' | b'[' | b'{' => {
                    depth += 1;
                }
                b')' | b']' | b'}' => {
                    depth -= 1;
                }
                _ => {
                    if ((c == sep) && (depth == 0)) {
                        parts.push(trim_space(&(slice_str(s, start, i))));
                        start = (i + 1);
                    }
                }
            }
        }
        i += 1;
    }
    parts.push(trim_space(&(slice_from(s, start))));
    return parts.clone();
    Default::default()
}

// 💡 matchingClose は s[open] の開き括弧に対応する閉じ括弧の位置を返す
#[allow(
    unused_mut,
    unused_parens,
    unused_labels,
    unreachable_code,
    unused_assignments
)]
fn matching_close(s: &str, mut open: i64) -> i64 {
    let mut pairs = [(b'(', b')'), (b'[', b']'), (b'{', b'}')]
        .into_iter()
        .collect::<std::collections::HashMap<u8, u8>>();
    let (mut close_ch, mut ok) = match pairs.get(&(byte_at(s, open))) {
        Some(v) => (*v, true),
        None => (0u8, false),
    };
    if (!ok) {
        return (-1);
    }
    let mut depth = 0;
    let mut i = open;
    'lp12: loop {
        if !(i < (s.len() as i64)) {
            break;
        }
        let mut c = byte_at(s, i);
        if (((c == b'"') || (c == b'\'')) || (c == b'`')) {
            i += 1;
            'lp13: while ((i < (s.len() as i64)) && (byte_at(s, i) != c)) {
                if (byte_at(s, i) == b'\\') {
                    i += 1;
                }
                i += 1;
            }
            i += 1;
            continue 'lp12;
        }
        if (c == byte_at(s, open)) {
            depth += 1;
        }
        if (c == close_ch) {
            depth -= 1;
            if (depth == 0) {
                return i;
            }
        }
        i += 1;
    }
    return (-1);
    Default::default()
}

// 💡 unwrapOuter は全体を包む括弧を外す
#[allow(
    unused_mut,
    unused_parens,
    unused_labels,
    unreachable_code,
    unused_assignments
)]
fn unwrap_outer(mut s: String) -> String {
    s = trim_space(&s.clone());
    'lp14: while ((((s.clone().len() as i64) >= 2) && (byte_at(&s.clone(), 0) == b'('))
        && (matching_close(&s.clone(), 0) == ((s.clone().len() as i64) - 1)))
    {
        s = trim_space(&(slice_str(&s.clone(), 1, ((s.clone().len() as i64) - 1))));
    }
    return s.clone();
    Default::default()
}

#[allow(
    unused_mut,
    unused_parens,
    unused_labels,
    unreachable_code,
    unused_assignments
)]
fn strip_semi(s: &str) -> String {
    return trim_space(&(trim_suffix(&(trim_space(s)), ";")));
    Default::default()
}

// 💡 replaceOutside は文字列リテラル外だけ正規表現置換する（バッククォート含む）
#[allow(
    unused_mut,
    unused_parens,
    unused_labels,
    unreachable_code,
    unused_assignments
)]
fn replace_outside(s: &str, re: &str, repl: &str) -> String {
    let mut out: Vec<u8> = Vec::new();
    let mut i = 0;
    'lp15: while (i < (s.len() as i64)) {
        if (((byte_at(s, i) == b'"') || (byte_at(s, i) == b'\'')) || (byte_at(s, i) == b'`')) {
            let mut j = (i + 1);
            'lp16: while ((j < (s.len() as i64)) && (byte_at(s, j) != byte_at(s, i))) {
                if (byte_at(s, j) == b'\\') {
                    j += 1;
                }
                j += 1;
            }
            if (j < (s.len() as i64)) {
                j += 1;
            }
            out.extend_from_slice((slice_str(s, i, j)).as_bytes());
            i = j;
            continue 'lp15;
        }
        let mut j = i;
        'lp17: while ((((j < (s.len() as i64)) && (byte_at(s, j) != b'"'))
            && (byte_at(s, j) != b'\''))
            && (byte_at(s, j) != b'`'))
        {
            j += 1;
        }
        out.extend_from_slice((re_replace_all(re, &(slice_str(s, i, j)), repl)).as_bytes());
        i = j;
    }
    return String::from_utf8_lossy(&out).into_owned();
    Default::default()
}

// 💡 containsOutside は文字列外に部分文字列があるか調べる
#[allow(
    unused_mut,
    unused_parens,
    unused_labels,
    unreachable_code,
    unused_assignments
)]
fn contains_outside(s: &str, sub: &str) -> bool {
    let mut i = 0;
    'lp18: loop {
        if !(i < (s.len() as i64)) {
            break;
        }
        if (((byte_at(s, i) == b'"') || (byte_at(s, i) == b'\'')) || (byte_at(s, i) == b'`')) {
            let mut q = byte_at(s, i);
            i += 1;
            'lp19: while ((i < (s.len() as i64)) && (byte_at(s, i) != q)) {
                if (byte_at(s, i) == b'\\') {
                    i += 1;
                }
                i += 1;
            }
            i += 1;
            continue 'lp18;
        }
        if (slice_from(s, i)).starts_with(sub) {
            return true;
        }
        i += 1;
    }
    return false;
    Default::default()
}

// 📌 文字列補間の変換
// 💡 convertInterpolation は各言語の文字列補間を連結式へ変換する
impl RevCtx {
    #[allow(
        unused_mut,
        unused_parens,
        unused_labels,
        unreachable_code,
        unused_assignments
    )]
    fn convert_interpolation(&mut self, s: &str) -> Result<String, String> {
        let mut out: Vec<u8> = Vec::new();
        let mut i = 0;
        'lp20: while (i < (s.len() as i64)) {
            // 💡 C# の $"..." と TypeScript のテンプレートリテラル
            let mut is_dollar = (((byte_at(s, i) == b'$') && ((i + 1) < (s.len() as i64)))
                && (byte_at(s, (i + 1)) == b'"'));
            if ((byte_at(s, i) == b'`') || is_dollar) {
                let mut quote = b'`';
                let mut start = i;
                if is_dollar {
                    quote = b'"';
                    i += 1;
                }
                let mut j = (i + 1);
                let mut parts: Vec<String> = Vec::new();
                let mut lit_start = j;
                'lp21: while ((j < (s.len() as i64)) && (byte_at(s, j) != quote)) {
                    if (byte_at(s, j) == b'\\') {
                        j += 2;
                        continue 'lp21;
                    }
                    if (((byte_at(s, j) == b'$') && ((j + 1) < (s.len() as i64)))
                        && (byte_at(s, (j + 1)) == b'{'))
                    {
                        if (j > lit_start) {
                            parts.push(go_quote(&(slice_str(s, lit_start, j))));
                        }
                        let mut end = matching_close(s, (j + 1));
                        if (end < 0) {
                            return Err("文字列補間が閉じていません".to_string());
                        }
                        parts.push(("str(".to_string() + &(slice_str(s, (j + 2), end))) + ")");
                        j = (end + 1);
                        lit_start = j;
                        continue 'lp21;
                    }
                    if (is_dollar && (byte_at(s, j) == b'{')) {
                        if (((j + 1) < (s.len() as i64)) && (byte_at(s, (j + 1)) == b'{')) {
                            j += 2;
                            continue 'lp21;
                        }
                        if (j > lit_start) {
                            parts.push(go_quote(&(slice_str(s, lit_start, j))));
                        }
                        let mut end = matching_close(s, j);
                        if (end < 0) {
                            return Err("文字列補間が閉じていません".to_string());
                        }
                        let mut inner = slice_str(s, (j + 1), end);
                        let mut k = index_any(&inner.clone(), ":,");
                        if (k >= 0) {
                            return Err("書式指定付き文字列補間は未対応です".to_string());
                        }
                        parts.push(("str(".to_string() + &inner.clone()) + ")");
                        j = (end + 1);
                        lit_start = j;
                        continue 'lp21;
                    }
                    j += 1;
                }
                if (j >= (s.len() as i64)) {
                    return Err("文字列が閉じていません".to_string());
                }
                if ((parts.clone().len() as i64) == 0) {
                    out.extend_from_slice((go_quote(&(slice_str(s, (i + 1), j)))).as_bytes());
                } else {
                    if (j > lit_start) {
                        parts.push(go_quote(&(slice_str(s, lit_start, j))));
                    }
                    out.extend_from_slice(
                        (("(".to_string() + &((parts).join(" + "))) + ")").as_bytes(),
                    );
                }
                let _ = start;
                i = (j + 1);
                continue 'lp20;
            }
            if (byte_at(s, i) == b'"') {
                let mut j = (i + 1);
                let mut parts: Vec<String> = Vec::new();
                let mut lit_start = j;
                'lp22: while ((j < (s.len() as i64)) && (byte_at(s, j) != b'"')) {
                    if (byte_at(s, j) == b'\\') {
                        // 💡 Swift の \(expr) 補間
                        if (((self.lang.clone() == "swift") && ((j + 1) < (s.len() as i64)))
                            && (byte_at(s, (j + 1)) == b'('))
                        {
                            if j > lit_start {
                                parts.push(go_quote(&unescape_basic(&slice_str(s, lit_start, j))));
                            }
                            let mut end = matching_close(s, (j + 1));
                            if (end < 0) {
                                return Err("文字列補間が閉じていません".to_string());
                            }
                            parts.push(("str(".to_string() + &(slice_str(s, (j + 2), end))) + ")");
                            j = (end + 1);
                            lit_start = j;
                            continue 'lp22;
                        }
                        j += 2;
                        continue 'lp22;
                    }
                    // 💡 Ruby の #{expr} / PHP の {$expr}
                    if (((((self.lang.clone() == "ruby") && (byte_at(s, j) == b'#'))
                        && ((j + 1) < (s.len() as i64)))
                        && (byte_at(s, (j + 1)) == b'{'))
                        || ((((self.lang.clone() == "php") && (byte_at(s, j) == b'{'))
                            && ((j + 1) < (s.len() as i64)))
                            && (byte_at(s, (j + 1)) == b'$')))
                    {
                        if j > lit_start {
                            parts.push(go_quote(&unescape_basic(&slice_str(s, lit_start, j))));
                        }
                        let mut open = (j + 1);
                        if (self.lang.clone() == "php") {
                            open = j;
                        }
                        let mut end = matching_close(s, open);
                        if (end < 0) {
                            return Err("文字列補間が閉じていません".to_string());
                        }
                        parts.push(("str(".to_string() + &(slice_str(s, (open + 1), end))) + ")");
                        j = (end + 1);
                        lit_start = j;
                        continue 'lp22;
                    }
                    // 💡 Kotlin/PHP の $name / ${expr}
                    if ((((self.lang.clone() == "kotlin") || (self.lang.clone() == "php"))
                        && (byte_at(s, j) == b'$'))
                        && ((j + 1) < (s.len() as i64)))
                    {
                        if (byte_at(s, (j + 1)) == b'{') {
                            if j > lit_start {
                                parts.push(go_quote(&unescape_basic(&slice_str(s, lit_start, j))));
                            }
                            let mut end = matching_close(s, (j + 1));
                            if (end < 0) {
                                return Err("文字列補間が閉じていません".to_string());
                            }
                            parts.push(("str(".to_string() + &(slice_str(s, (j + 2), end))) + ")");
                            j = (end + 1);
                            lit_start = j;
                            continue 'lp22;
                        }
                        if is_ident_start(byte_at(s, (j + 1))) {
                            if j > lit_start {
                                parts.push(go_quote(&unescape_basic(&slice_str(s, lit_start, j))));
                            }
                            let mut k = (j + 1);
                            'lp23: while ((k < (s.len() as i64))
                                && (is_ident_start(byte_at(s, k))
                                    || ((byte_at(s, k) >= b'0') && (byte_at(s, k) <= b'9'))))
                            {
                                k += 1;
                            }
                            parts.push(("str(".to_string() + &(slice_str(s, (j + 1), k))) + ")");
                            j = k;
                            lit_start = j;
                            continue 'lp22;
                        }
                    }
                    j += 1;
                }
                if (j >= (s.len() as i64)) {
                    out.extend_from_slice((slice_from(s, i)).as_bytes());
                    break 'lp20;
                }
                if ((parts.clone().len() as i64) == 0) {
                    out.extend_from_slice((slice_str(s, i, (j + 1))).as_bytes());
                } else {
                    if j > lit_start {
                        parts.push(go_quote(&unescape_basic(&slice_str(s, lit_start, j))));
                    }
                    out.extend_from_slice(
                        (("(".to_string() + &((parts).join(" + "))) + ")").as_bytes(),
                    );
                }
                i = (j + 1);
                continue 'lp20;
            }
            if (byte_at(s, i) == b'\'') {
                let mut j = (i + 1);
                'lp24: while ((j < (s.len() as i64)) && (byte_at(s, j) != b'\'')) {
                    if (byte_at(s, j) == b'\\') {
                        j += 1;
                    }
                    j += 1;
                }
                if (j < (s.len() as i64)) {
                    j += 1;
                }
                out.extend_from_slice((slice_str(s, i, j)).as_bytes());
                i = j;
                continue 'lp20;
            }
            out.push(byte_at(s, i));
            i += 1;
        }
        return Ok(String::from_utf8_lossy(&out).into_owned());
        Ok(Default::default())
    }
}

#[allow(
    unused_mut,
    unused_parens,
    unused_labels,
    unreachable_code,
    unused_assignments
)]
fn is_ident_start(mut b: u8) -> bool {
    return ((((b == b'_') || b.is_ascii_uppercase()) || b.is_ascii_lowercase()) || (b >= 0x80));
    Default::default()
}

// 💡 unescapeBasic は補間分割時にリテラル部分のエスケープを戻す
// 📌 呼び出しの書き換え
// 💡 callHandler は呼び出し名と引数（変換済み）から置換文字列を返す
// 💡 rewriteCalls は文字列外の関数呼び出しを内側から書き換える
impl RevCtx {
    #[allow(
        unused_mut,
        unused_parens,
        unused_labels,
        unreachable_code,
        unused_assignments
    )]
    fn rewrite_calls(&mut self, s: &str) -> Result<String, String> {
        let mut out: Vec<u8> = Vec::new();
        let mut i = 0;
        'lp25: while (i < (s.len() as i64)) {
            let mut ch = byte_at(s, i);
            if (((ch == b'"') || (ch == b'\'')) || (ch == b'`')) {
                let mut j = (i + 1);
                'lp26: while ((j < (s.len() as i64)) && (byte_at(s, j) != ch)) {
                    if (byte_at(s, j) == b'\\') {
                        j += 1;
                    }
                    j += 1;
                }
                if (j < (s.len() as i64)) {
                    j += 1;
                }
                out.extend_from_slice((slice_str(s, i, j)).as_bytes());
                i = j;
                continue 'lp25;
            }
            if is_ident_start(ch) {
                let mut j = i;
                'lp27: while ((j < (s.len() as i64))
                    && (is_ident_start(byte_at(s, j))
                        || ((byte_at(s, j) >= b'0') && (byte_at(s, j) <= b'9'))))
                {
                    j += 1;
                }
                // 💡 a.b.c / a::b::c 形式の修飾名を取り込む
                'lp28: loop {
                    if (((((j + 1) < (s.len() as i64)) && (byte_at(s, j) == b':'))
                        && (byte_at(s, (j + 1)) == b':'))
                        && is_ident_start(byte_at(s, (j + 2))))
                    {
                        j += 2;
                        'lp29: while ((j < (s.len() as i64))
                            && (is_ident_start(byte_at(s, j))
                                || ((byte_at(s, j) >= b'0') && (byte_at(s, j) <= b'9'))))
                        {
                            j += 1;
                        }
                        continue 'lp28;
                    }
                    if ((((j + 1) < (s.len() as i64)) && (byte_at(s, j) == b'.'))
                        && is_ident_start(byte_at(s, (j + 1))))
                    {
                        // 💡 メソッド呼び出しは後段で扱うため、既知の修飾名だけ取り込む
                        let mut rest = slice_from(s, (j + 1));
                        let mut known = false;
                        'lp30: for p in vec![
                            "out.println".to_string(),
                            "out.print".to_string(),
                            "WriteLine".to_string(),
                            "Write".to_string(),
                            "trunc".to_string(),
                            "valueOf".to_string(),
                            "parseInt".to_string(),
                            "parseDouble".to_string(),
                            "to_string".to_string(),
                            "stoi".to_string(),
                            "stod".to_string(),
                            "floor".to_string(),
                            "log".to_string(),
                            "println".to_string(),
                            "print".to_string(),
                            "ToString".to_string(),
                        ]
                        .into_iter()
                        {
                            let mut p = p;
                            if rest.clone().starts_with(&p.clone()) {
                                known = true;
                            }
                        }
                        if (!known) {
                            break 'lp28;
                        }
                        j += 1;
                        'lp31: while ((j < (s.len() as i64))
                            && (is_ident_start(byte_at(s, j))
                                || ((byte_at(s, j) >= b'0') && (byte_at(s, j) <= b'9'))))
                        {
                            j += 1;
                        }
                        continue 'lp28;
                    }
                    break 'lp28;
                }
                let mut name = slice_str(s, i, j);
                let mut k = j;
                'lp32: while ((k < (s.len() as i64)) && (byte_at(s, k) == b' ')) {
                    k += 1;
                }
                // 💡 Rust マクロ vec![...] / println!(...)
                if ((((k + 1) < (s.len() as i64)) && (byte_at(s, k) == b'!'))
                    && ((byte_at(s, (k + 1)) == b'(') || (byte_at(s, (k + 1)) == b'[')))
                {
                    let mut end = matching_close(s, (k + 1));
                    if (end < 0) {
                        return Err(format!("マクロ呼び出しが閉じていません: {}", name.clone()));
                    }
                    let (mut inner, mut err) =
                        split_result(self.rewrite_calls(&(slice_str(s, (k + 2), end))));
                    if err.clone().is_some() {
                        return err.clone().map_or(Ok("".to_string()), Err);
                    }
                    let mut args = split_top(&inner.clone(), b',');
                    if (trim_space(&inner.clone()).is_empty()) {
                        args = Vec::new();
                    }
                    let (mut repl, mut ok, mut err) =
                        split_result2(self.call_handler(&(name.clone() + "!"), args.clone()));
                    if err.clone().is_some() {
                        return err.clone().map_or(Ok("".to_string()), Err);
                    }
                    if ok {
                        out.extend_from_slice(repl.clone().as_bytes());
                    } else {
                        out.extend_from_slice((slice_str(s, i, (end + 1))).as_bytes());
                    }
                    i = (end + 1);
                    continue 'lp25;
                }
                if ((k < (s.len() as i64)) && (byte_at(s, k) == b'(')) {
                    let mut end = matching_close(s, k);
                    if (end < 0) {
                        return Err(format!("呼び出しが閉じていません: {}", name.clone()));
                    }
                    let (mut inner, mut err) =
                        split_result(self.rewrite_calls(&(slice_str(s, (k + 1), end))));
                    if err.clone().is_some() {
                        return err.clone().map_or(Ok("".to_string()), Err);
                    }
                    let mut args: Vec<String> = Vec::new();
                    if (!trim_space(&inner.clone()).is_empty()) {
                        args = split_top(&inner.clone(), b',');
                    }
                    args = self.strip_arg_labels(args.clone());
                    let (mut repl, mut ok, mut err) =
                        split_result2(self.call_handler(&name.clone(), args.clone()));
                    if err.clone().is_some() {
                        return err.clone().map_or(Ok("".to_string()), Err);
                    }
                    if ok {
                        out.extend_from_slice(repl.clone().as_bytes());
                    } else {
                        out.extend_from_slice(
                            (((name.clone() + "(") + &((args).join(", "))) + ")").as_bytes(),
                        );
                    }
                    i = (end + 1);
                    continue 'lp25;
                }
                out.extend_from_slice(name.clone().as_bytes());
                i = j;
                continue 'lp25;
            }
            out.push(ch);
            i += 1;
        }
        return Ok(String::from_utf8_lossy(&out).into_owned());
        Ok(Default::default())
    }
}

// 💡 stripArgLabels は Swift/Kotlin/C# の引数ラベルを取り除く
impl RevCtx {
    #[allow(
        unused_mut,
        unused_parens,
        unused_labels,
        unreachable_code,
        unused_assignments
    )]
    fn strip_arg_labels(&mut self, mut args: Vec<String>) -> Vec<String> {
        'sw33: {
            match self.lang.as_str() {
                "swift" | "csharp" => {
                    'lp34: for (i, a) in args.clone().into_iter().enumerate() {
                        let i = i as i64;
                        let mut a = a;
                        let mut m =
                            re_captures("^[A-Za-z_]\\w*:\\s*(.+)$", &(trim_space(&a.clone())));
                        if !m.clone().is_empty() {
                            let __t1 = (i) as usize;
                            args[__t1] = m.clone()[1_usize].clone();
                        }
                    }
                }
                "kotlin" => {
                    'lp35: for (i, a) in args.clone().into_iter().enumerate() {
                        let i = i as i64;
                        let mut a = a;
                        let mut m =
                            re_captures("^[A-Za-z_]\\w*\\s*=\\s*(.+)$", &(trim_space(&a.clone())));
                        if !m.clone().is_empty() {
                            let __t2 = (i) as usize;
                            args[__t2] = m.clone()[1_usize].clone();
                        }
                    }
                }
                _ => {}
            }
        }
        return args.clone();
        Default::default()
    }
}

// 💡 receiverStart は .method の直前にあるレシーバ式の開始位置を探す
#[allow(
    unused_mut,
    unused_parens,
    unused_labels,
    unreachable_code,
    unused_assignments
)]
fn receiver_start(s: &str, mut dot: i64) -> i64 {
    let mut i = (dot - 1);
    'lp36: while ((i >= 0) && (byte_at(s, i) == b' ')) {
        i -= 1;
    }
    'lp37: while (i >= 0) {
        let mut c = byte_at(s, i);
        if ((c == b'"') || (c == b'\'')) {
            // 💡 文字列リテラルの開始位置まで戻る
            i -= 1;
            'lp38: while ((i >= 0) && (byte_at(s, i) != c)) {
                if ((i > 0) && (byte_at(s, (i - 1)) == b'\\')) {
                    i -= 1;
                }
                i -= 1;
            }
            return i;
        }
        if ((c == b')') || (c == b']')) {
            let mut open = b'(';
            if (c == b']') {
                open = b'[';
            }
            let mut depth = 0;
            'lp39: while (i >= 0) {
                if (byte_at(s, i) == c) {
                    depth += 1;
                }
                if (byte_at(s, i) == open) {
                    depth -= 1;
                    if (depth == 0) {
                        break 'lp39;
                    }
                }
                i -= 1;
            }
            i -= 1;
            continue 'lp37;
        }
        if ((is_ident_start(c) || c.is_ascii_digit()) || (c == b'.')) {
            i -= 1;
            continue 'lp37;
        }
        break 'lp37;
    }
    return (i + 1);
    Default::default()
}

// 💡 rewriteMethodCalls は .len()/.push(x) 等のメソッド呼び出しを書き換える
impl RevCtx {
    #[allow(
        unused_mut,
        unused_parens,
        unused_labels,
        unreachable_code,
        unused_assignments
    )]
    fn rewrite_method_calls(&mut self, mut s: String) -> Result<String, String> {
        let mut iter = 0;
        'lp40: loop {
            if !(iter < 64) {
                break;
            }
            let mut loc = re_captures_index(METHOD_CALL_RE, &s.clone());
            let mut found = false;
            'lp41: while !loc.clone().is_empty() {
                // 💡 文字列内の一致は飛ばす
                if inside_string(&s.clone(), loc.clone()[0_usize]) {
                    let mut next = re_captures_index(
                        METHOD_CALL_RE,
                        &(slice_from(&s.clone(), loc.clone()[1_usize])),
                    );
                    if next.clone().is_empty() {
                        loc = Vec::new();
                        break 'lp41;
                    }
                    loc = vec![
                        (next.clone()[0_usize] + loc.clone()[1_usize]),
                        (next.clone()[1_usize] + loc.clone()[1_usize]),
                        (next.clone()[2_usize] + loc.clone()[1_usize]),
                        (next.clone()[3_usize] + loc.clone()[1_usize]),
                    ];
                    continue 'lp41;
                }
                break 'lp41;
            }
            if loc.clone().is_empty() {
                return Ok(replace_all_str(&s.clone(), "\u{0}", "."));
            }
            let mut method = slice_str(&s.clone(), loc.clone()[2_usize], loc.clone()[3_usize]);
            let mut open = (loc.clone()[1_usize] - 1);
            let mut end = matching_close(&s.clone(), open);
            if (end < 0) {
                return Ok(replace_all_str(&s.clone(), "\u{0}", "."));
            }
            let mut inner = slice_str(&s.clone(), (open + 1), end);
            let mut args: Vec<String> = Vec::new();
            if (!trim_space(&inner.clone()).is_empty()) {
                args = split_top(&inner.clone(), b',');
            }
            let mut start = receiver_start(&s.clone(), loc.clone()[0_usize]);
            let mut recv = trim_space(&(slice_str(&s.clone(), start, loc.clone()[0_usize])));
            let mut repl = String::new();
            'sw42: {
                match method.as_str() {
                    "len" | "length" | "size" | "count" => {
                        if ((args.clone().len() as i64) == 0) {
                            repl = (("len(".to_string() + &recv.clone()) + ")");
                        }
                    }
                    "toString" | "to_string" | "to_s" => {
                        if ((args.clone().len() as i64) == 0) {
                            repl = (("str(".to_string() + &recv.clone()) + ")");
                        }
                    }
                    "toInt" | "to_i" => {
                        if ((args.clone().len() as i64) == 0) {
                            repl = (("int(".to_string() + &recv.clone()) + ")");
                        }
                    }
                    "clone" | "to_owned" | "unwrap" | "message" | "iter" | "into_iter"
                    | "to_vec" | "as_str" => {
                        if (((args.clone().len() as i64) == 0) && (method.clone() != "message")) {
                            repl = recv.clone();
                        }
                    }
                    "get" => {
                        if ((args.clone().len() as i64) == 1) {
                            repl =
                                (((recv.clone() + "[") + &(args.clone()[0_usize].clone())) + "]");
                        }
                    }
                    "push" | "add" | "append" | "push_back" => {
                        // 💡 文としての push は代入へ戻す（式中では push() として扱う）
                        if ((args.clone().len() as i64) == 1) {
                            repl = (((("push(".to_string() + &recv.clone()) + ", ")
                                + &(args.clone()[0_usize].clone()))
                                + ")");
                        }
                    }
                    "put" | "insert" => {
                        if ((args.clone().len() as i64) == 2) {
                            repl = ((((recv.clone() + "[") + &(args.clone()[0_usize].clone()))
                                + "] = ")
                                + &(args.clone()[1_usize].clone()));
                        }
                    }
                    "await" if ((args.clone().len() as i64) == 0) => {
                        repl = ("await ".to_string() + &recv.clone());
                    }
                    _ => {}
                }
            }
            if (repl.clone() == "") {
                // 💡 書き換え対象でないメソッドはそのまま残し、次を探すため印を付ける
                s = ((slice_to(&s.clone(), loc.clone()[0_usize]) + "\u{0}")
                    + &(slice_from(&s.clone(), (loc.clone()[0_usize] + 1))));
                iter += 1;
                continue 'lp40;
            }
            found = true;
            s = ((slice_to(&s.clone(), start) + &repl.clone())
                + &(slice_from(&s.clone(), (end + 1))));
            let _ = found;
            iter += 1;
        }
        return Ok(replace_all_str(&s.clone(), "\u{0}", "."));
        Ok(Default::default())
    }
}

// 💡 rewritePropertyCalls は括弧なしの .to_s/.to_i を変換する（Ruby）
impl RevCtx {
    #[allow(
        unused_mut,
        unused_parens,
        unused_labels,
        unreachable_code,
        unused_assignments
    )]
    fn rewrite_property_calls(&mut self, mut s: String) -> String {
        if (self.lang.clone() != "ruby") {
            return s.clone();
        }
        let mut iter = 0;
        'lp43: loop {
            if !(iter < 32) {
                break;
            }
            let mut loc = re_captures_index(PROPERTY_CALL_RE, &s.clone());
            if (loc.clone().is_empty() || inside_string(&s.clone(), loc.clone()[0_usize])) {
                break 'lp43;
            }
            // 💡 .to_s(...) 形式はメソッド書き換え側で処理済み
            if ((loc.clone()[1_usize] < (s.clone().len() as i64))
                && (byte_at(&s.clone(), loc.clone()[1_usize]) == b'('))
            {
                return s.clone();
            }
            let mut start = receiver_start(&s.clone(), loc.clone()[0_usize]);
            let mut recv = trim_space(&(slice_str(&s.clone(), start, loc.clone()[0_usize])));
            if (recv.clone() == "") {
                return s.clone();
            }
            let mut fn_ = "str".to_string();
            if (slice_str(&s.clone(), loc.clone()[2_usize], loc.clone()[3_usize]) == "to_i") {
                fn_ = "int".to_string();
            }
            s = (((((slice_to(&s.clone(), start) + &fn_.clone()) + "(") + &recv.clone()) + ")")
                + &(slice_from(&s.clone(), loc.clone()[1_usize])));
            iter += 1;
        }
        // 💡 既知メソッドの括弧なし呼び出し p.sum -> p.sum()
        let mut method_re = "\\.(\\w+)\\b";
        let mut iter = 0;
        'lp44: loop {
            if !(iter < 32) {
                break;
            }
            let mut loc = re_captures_index(method_re, &s.clone());
            if (loc.clone().is_empty() || inside_string(&s.clone(), loc.clone()[0_usize])) {
                return replace_all_str(&s.clone(), "\u{0}", ".");
            }
            let mut name = slice_str(&s.clone(), loc.clone()[2_usize], loc.clone()[3_usize]);
            if ((loc.clone()[1_usize] < (s.clone().len() as i64))
                && (byte_at(&s.clone(), loc.clone()[1_usize]) == b'('))
            {
                // 💡 括弧付きは対象外として印を付けて次へ
                s = ((slice_to(&s.clone(), loc.clone()[0_usize]) + "\u{0}")
                    + &(slice_from(&s.clone(), (loc.clone()[0_usize] + 1))));
                iter += 1;
                continue 'lp44;
            }
            let mut known = false;
            'lp45: for (_, methods) in self.class_methods.clone().into_iter() {
                let mut methods = methods;
                if methods.get(&(name.clone())).copied().unwrap_or(false) {
                    known = true;
                }
            }
            if (!known) {
                s = ((slice_to(&s.clone(), loc.clone()[0_usize]) + "\u{0}")
                    + &(slice_from(&s.clone(), (loc.clone()[0_usize] + 1))));
                iter += 1;
                continue 'lp44;
            }
            s = ((slice_to(&s.clone(), loc.clone()[1_usize]) + "()")
                + &(slice_from(&s.clone(), loc.clone()[1_usize])));
            iter += 1;
        }
        return replace_all_str(&s.clone(), "\u{0}", ".");
        Default::default()
    }
}

// 💡 insideString は位置 pos が文字列リテラル内か調べる
#[allow(
    unused_mut,
    unused_parens,
    unused_labels,
    unreachable_code,
    unused_assignments
)]
fn inside_string(s: &str, mut pos: i64) -> bool {
    let mut i = 0;
    'lp46: loop {
        if !((i < pos) && (i < (s.len() as i64))) {
            break;
        }
        let mut c = byte_at(s, i);
        if (((c == b'"') || (c == b'\'')) || (c == b'`')) {
            i += 1;
            'lp47: while ((i < (s.len() as i64)) && (byte_at(s, i) != c)) {
                if (byte_at(s, i) == b'\\') {
                    i += 1;
                }
                i += 1;
            }
            if (i >= pos) {
                return true;
            }
        }
        i += 1;
    }
    return false;
    Default::default()
}

// 📌 式の変換
impl RevCtx {
    #[allow(
        unused_mut,
        unused_parens,
        unused_labels,
        unreachable_code,
        unused_assignments
    )]
    fn emit(&mut self, s: &str) {
        self.out.push(("    ").repeat((self.depth) as usize) + s);
    }
}

// 💡 expr は各言語の式を UniLang 式へ変換する
impl RevCtx {
    #[allow(
        unused_mut,
        unused_parens,
        unused_labels,
        unreachable_code,
        unused_assignments
    )]
    fn expr(&mut self, mut s: String) -> Result<String, String> {
        s = trim_space(&s.clone());
        s = strip_semi(&s.clone());
        if (s.clone() == "") {
            return Err(self.errf("式が空です".to_string()));
        }
        // 💡 生成コード特有の形を先に処理する
        if (self.lang.clone() == "typescript") {
            let mut m = re_captures(
                "^Array\\.from\\(\\{length:\\s*(.+)\\},\\s*\\(_,\\s*\\w+\\)\\s*=>\\s*\\w+\\)$",
                &(unwrap_outer(s.clone())),
            );
            if !m.clone().is_empty() {
                let (mut inner, mut err) = split_result(self.expr(m.clone()[1_usize].clone()));
                if err.clone().is_some() {
                    return err.clone().map_or(Ok("".to_string()), Err);
                }
                return Ok(("range(".to_string() + &inner.clone()) + ")");
            }
        }
        let mut err: Option<String> = None;
        let (__t1, __t2) = split_result(self.convert_interpolation(&s.clone()));
        s = __t1;
        err = __t2;
        if err.clone().is_some() {
            return Err(self.errf(err.clone().unwrap_or_default().to_string()));
        }
        // 💡 言語別の字句置換
        'sw48: {
            match self.lang.as_str() {
                "php" => {
                    if (re_match("\\bfn\\s*\\(", &s.clone()) && s.clone().contains("=>")) {
                        return Err(self.errf(format!("アロー関数は未対応です: {}", s.clone())));
                    }
                    s = replace_outside(&s.clone(), "=>", ":");
                    s = php_concat(&s.clone());
                    s = replace_outside(&s.clone(), "\\$this->", "this.");
                    s = replace_outside(&s.clone(), "parent::__construct\\(", "super.init(");
                    s = replace_outside(&s.clone(), "parent::(\\w+)\\(", "super.$1(");
                    s = replace_outside(&s.clone(), "\\$(\\w+)", "$1");
                    s = replace_outside(&s.clone(), "->", ".");
                    s = replace_outside(&s.clone(), &(word_re("null")), "null");
                    s = replace_outside(&s.clone(), "(?i)\\btrue\\b", "true");
                    s = replace_outside(&s.clone(), "(?i)\\bfalse\\b", "false");
                    s = replace_outside(&s.clone(), "(?i)\\bnull\\b", "null");
                    s = replace_outside(&s.clone(), &(word_re("nil")), "null");
                }
                "ruby" => {
                    s = replace_outside(&s.clone(), "@(\\w+)", "this.$1");
                    s = replace_outside(&s.clone(), &(word_re("nil")), "null");
                    s = replace_outside(&s.clone(), &(word_re("self")), "this");
                    s = replace_outside(&s.clone(), "\\bsuper\\(", "super.init(");
                    s = replace_outside(&s.clone(), &(word_re("and")), "&&");
                    s = replace_outside(&s.clone(), &(word_re("or")), "||");
                    s = replace_outside(&s.clone(), "\\bnot\\s+", "!");
                    // 💡 ハッシュロケットとシンボルキー
                    s = replace_outside(&s.clone(), "=>", ":");
                    s = replace_outside(&s.clone(), "([{\\[,]\\s*)(\\w+):", "$1\"$2\":");
                    s = replace_outside(&s.clone(), "([\\s\\(\\[,=]):([A-Za-z_]\\w*)", "$1\"$2\"");
                }
                "rust" | "kotlin" | "swift" => {
                    s = replace_outside(&s.clone(), &(word_re("nil")), "null");
                    s = replace_outside(&s.clone(), &(word_re("None")), "null");
                    s = replace_outside(&s.clone(), &(word_re("self")), "this");
                }
                "c" | "cpp" => {
                    if (self.lang.clone() == "cpp") {
                        // 💡 基底クラスのメソッド呼び出し Animal::speak() -> super.speak()
                        s = replace_outside(&s.clone(), "\\b[A-Z]\\w*::(\\w+)\\(", "super.$1(");
                    }
                    s = replace_outside(&s.clone(), &(word_re("NULL")), "null");
                    s = replace_outside(&s.clone(), &(word_re("nullptr")), "null");
                    s = replace_outside(&s.clone(), "this->", "this.");
                    s = replace_outside(&s.clone(), "(\\w+)->(\\w+)", "$1.$2");
                }
                _ => {}
            }
        }
        if (self.lang.clone() == "swift") {
            s = replace_outside(&s.clone(), "\\btry[!?]?\\s+", "");
        }
        if (self.generated && (self.lang.clone() == "rust")) {
            s = replace_outside(&s.clone(), "\\bV::Null\\b", "null");
            s = replace_outside(&s.clone(), "\\.to_string\\(\\)", "");
            s = replace_outside(&s.clone(), "\\.clone\\(\\)", "");
        }
        if (self.lang.clone() == "php") {
            s = replace_outside(&s.clone(), "\\bnew\\s+ArrayObject\\(", "(");
        }
        if (self.lang.clone() == "swift") {
            s = replace_outside(&s.clone(), "\\[:\\]", "{}");
        }
        s = replace_outside(&s.clone(), "\\b(mutableListOf|mutableMapOf|listOf|mapOf|hashMapOf|arrayListOf|ArrayList|HashMap|LinkedHashMap|List|Map|Dictionary)<[^>]*>\\(", "$1(");
        s = replace_outside(&s.clone(), "===", "==");
        s = replace_outside(&s.clone(), "!==", "!=");
        s = replace_outside(&s.clone(), "\\bnew\\s+(\\w+)\\s*\\(", "$1(");
        if (self.lang.clone() == "ruby") {
            s = replace_outside(&s.clone(), "\\b([A-Z]\\w*)\\.new\\s*\\(", "$1(");
        }
        if (((self.lang.clone() == "typescript") || (self.lang.clone() == "java"))
            || (self.lang.clone() == "csharp"))
        {
            s = replace_outside(&s.clone(), "\\bsuper\\(", "super.init(");
            s = replace_outside(&s.clone(), "\\bbase\\(", "super.init(");
            s = replace_outside(&s.clone(), "\\bbase\\.(\\w+)\\(", "super.$1(");
        }
        if self.lang == "php" {
            s = replace_outside(&s, r"\bself::(\w+)\(", "this.$1(");
            s = replace_outside(&s, r"\bstatic::(\w+)\(", "this.$1(");
            s = replace_outside(&s, r"\b([A-Z]\w*)::(\w+)\(", "$1.$2(");
            s = replace_outside(&s, r"\b([A-Z]\w*)::\$(\w+)", "$1.$2");
            let mut flats: Vec<(String, String)> = self
                .static_fields
                .iter()
                .map(|(k, v)| (k.clone(), v.clone()))
                .collect();
            flats.sort();
            for (flat, dotted) in flats {
                s = replace_outside(&s, &word_re(&flat), &dotted);
            }
        }
        if self.lang == "ruby" {
            s = re_replace_all_func(
                r#"\b[A-Z]\w*\.instance_method\("(\w+)"\)\.bind_call\(this(?:,\s*)?"#,
                &s,
                &|m: &str| {
                    let mm = re_captures(r#"instance_method\("(\w+)"\)"#, m);
                    let mut name = mm.get(1).cloned().unwrap_or_default();
                    if name == "initialize" {
                        name = "init".to_string();
                    }
                    format!("super.{}(", name)
                },
            );
            s = re_replace_all(r#"\bthis\.send\("(\w+)"(?:,\s*)?"#, &s, "this.$1(");
            s = re_replace_all(r"\bthis\.send\(:(\w+)(?:,\s*)?", &s, "this.$1(");
            s = re_replace_all(r#"\bsend\("(\w+)"(?:,\s*)?"#, &s, "this.$1(");
            s = re_replace_all(r"\bsend\(:(\w+)(?:,\s*)?", &s, "this.$1(");
            s = replace_outside_func(&s, r"\b([A-Z]\w*)\.new\b(\s*\()?", |m: &str| {
                let mm = re_captures(r"^([A-Z]\w*)\.new\b(\s*\()?", m);
                if mm.len() > 2 && !mm[2].is_empty() {
                    m.to_string()
                } else {
                    format!("{}()", mm.get(1).cloned().unwrap_or_default())
                }
            });
        }
        // 💡 呼び出しの書き換え（組み込み相当・生成ヘルパー）
        let (__t3, __t4) = split_result(self.rewrite_calls(&s.clone()));
        s = __t3;
        err = __t4;
        if err.clone().is_some() {
            if (err.clone().clone().unwrap_or_default()).contains("逆変換:") {
                return err.clone().map_or(Ok("".to_string()), Err);
            }
            return Err(self.errf(err.clone().unwrap_or_default().to_string()));
        }
        let (__t5, __t6) = split_result(self.rewrite_method_calls(s.clone()));
        s = __t5;
        err = __t6;
        if err.clone().is_some() {
            return Err(self.errf(err.clone().unwrap_or_default().to_string()));
        }
        s = self.rewrite_property_calls(s.clone());
        s = self.rewrite_length_property(s.clone());
        // 💡 キャスト・型注釈の除去
        s = self.strip_casts(s.clone());
        // 💡 数値リテラルの正規化
        s = normalize_numbers(s.clone());
        // 💡 辞書リテラルの括弧変換（PHP/Swift の [k: v] / [k => v]）
        s = convert_dict_brackets(s.clone());
        // 💡 push 相当のイディオム
        if (self.lang.clone() == "ruby") {
            let mut m = re_captures("^(.+?)\\s*\\+\\s*\\[(.*)\\]$", &(unwrap_outer(s.clone())));
            if (!m.clone().is_empty() && (!trim_space(&(m.clone()[2_usize].clone())).is_empty())) {
                let mut elems = split_top(&(m.clone()[2_usize].clone()), b',');
                let mut res = trim_space(&(m.clone()[1_usize].clone()));
                'lp49: for e in elems.clone().into_iter() {
                    let mut e = e;
                    res = (((("push(".to_string() + &res.clone()) + ", ") + &e.clone()) + ")");
                }
                s = res.clone();
            }
        }
        if (self.lang.clone() == "typescript") {
            let mut m = re_captures(
                "^\\[\\.\\.\\.\\((.+)\\),\\s*(.+)\\]$",
                &(unwrap_outer(s.clone())),
            );
            if !m.clone().is_empty() {
                s = (((("push(".to_string() + &(m.clone()[1_usize].clone())) + ", ")
                    + &(m.clone()[2_usize].clone()))
                    + ")");
            }
        }
        s = self.rewrite_bare_fields(&s.clone());
        // 💡 範囲外構文の明示エラー
        let mut err = split_unit(self.check_expr_unsupported(&s.clone()));
        if err.clone().is_some() {
            return err.clone().map_or(Ok("".to_string()), Err);
        }
        return Ok(s.clone());
        Ok(Default::default())
    }
}

// 💡 phpConcat は PHP の文字列連結 . を + へ変換する
#[allow(
    unused_mut,
    unused_parens,
    unused_labels,
    unreachable_code,
    unused_assignments
)]
fn php_concat(s: &str) -> String {
    let mut out: Vec<u8> = Vec::new();
    let mut i = 0;
    'lp50: loop {
        if !(i < (s.len() as i64)) {
            break;
        }
        let mut c = byte_at(s, i);
        if ((c == b'"') || (c == b'\'')) {
            let mut j = (i + 1);
            'lp51: while ((j < (s.len() as i64)) && (byte_at(s, j) != c)) {
                if (byte_at(s, j) == b'\\') {
                    j += 1;
                }
                j += 1;
            }
            if (j < (s.len() as i64)) {
                j += 1;
            }
            out.extend_from_slice((slice_str(s, i, j)).as_bytes());
            i = (j - 1);
            i += 1;
            continue 'lp50;
        }
        if (c == b'.') {
            let mut prev = 0_u8;
            if ((out.len() as i64) > 0) {
                let mut t = String::from_utf8_lossy(&out).into_owned();
                prev = byte_at(&t.clone(), ((t.clone().len() as i64) - 1));
            }
            let mut next = 0_u8;
            if ((i + 1) < (s.len() as i64)) {
                next = byte_at(s, (i + 1));
            }
            let mut is_float = ((prev.is_ascii_digit() && (next >= b'0')) && (next <= b'9'));
            if (((!is_float) && (next != b'.')) && (prev != b'.')) {
                out.extend_from_slice(" + ".as_bytes());
                i += 1;
                continue 'lp50;
            }
        }
        out.push(c);
        i += 1;
    }
    return String::from_utf8_lossy(&out).into_owned();
    Default::default()
}

impl RevCtx {
    fn rewrite_length_property(&mut self, s: String) -> String {
        let class_fields = self.class_fields.clone();
        replace_outside_func(
            &s,
            r"(\([^()]*\)|[\w]+(?:\.[\w]+)*)\.(length|size|count|Count|Length)\b",
            |m: &str| {
                let mm = re_captures(
                    r"^(\([^()]*\)|[\w]+(?:\.[\w]+)*)\.(length|size|count|Count|Length)$",
                    m,
                );
                if mm.len() < 3 {
                    return m.to_string();
                }
                let recv = mm[1].clone();
                let prop = mm[2].clone();
                if prop == "length" || prop == "Length" {
                    for fields in class_fields.values() {
                        if fields.get(&prop).copied().unwrap_or(false) && !recv.starts_with('(') {
                            let parts: Vec<&str> = recv.split('.').collect();
                            if parts.len() == 1
                                && parts[0]
                                    .chars()
                                    .next()
                                    .map(|c| c.is_ascii_uppercase())
                                    .unwrap_or(false)
                            {
                                return m.to_string();
                            }
                        }
                    }
                    return format!("len({})", recv);
                }
                let parts: Vec<&str> = recv.split('.').collect();
                let last = parts[parts.len() - 1];
                if last
                    .chars()
                    .next()
                    .map(|c| c.is_ascii_uppercase())
                    .unwrap_or(false)
                {
                    return m.to_string();
                }
                if recv == "this" || recv == "super" {
                    return m.to_string();
                }
                for fields in class_fields.values() {
                    if fields.get(&prop).copied().unwrap_or(false) {
                        return m.to_string();
                    }
                }
                format!("len({})", recv)
            },
        )
    }
}
fn strip_php_casts(s: &str) -> String {
    let mut s = s.to_string();
    for (name, fnname) in [("string", "str"), ("int", "int"), ("integer", "int")] {
        let needle = format!("({})", name);
        loop {
            let mut idx: Option<usize> = None;
            let mut i = 0;
            while i + needle.len() <= s.len() {
                if s[i..].starts_with(&needle) && !inside_string(&s, i as i64) {
                    idx = Some(i);
                    break;
                }
                i += s[i..].chars().next().map(|c| c.len_utf8()).unwrap_or(1);
            }
            let Some(idx) = idx else {
                break;
            };
            let mut j = idx + needle.len();
            while j < s.len() && s.as_bytes()[j] == b' ' {
                j += 1;
            }
            if j < s.len() && s.as_bytes()[j] == b'(' {
                let end = matching_close(&s, j as i64);
                if end < 0 {
                    break;
                }
                let end = end as usize;
                s = format!(
                    "{}{}({}){}",
                    &s[..idx],
                    fnname,
                    &s[j + 1..end],
                    &s[end + 1..]
                );
            } else {
                let mut k = j;
                while k < s.len() {
                    let b = s.as_bytes()[k];
                    if is_ident_start(b) || b.is_ascii_digit() || b == b'.' || b == b'$' {
                        k += s[k..].chars().next().map(|c| c.len_utf8()).unwrap_or(1);
                    } else {
                        break;
                    }
                }
                if k == j {
                    break;
                }
                s = format!("{}{}({}){}", &s[..idx], fnname, &s[j..k], &s[k..]);
            }
        }
    }
    replace_outside(&s, r"\((?:float|double|bool|boolean|array|object)\)\s*", "")
}
// 💡 stripCasts はキャストと型注釈を取り除く
impl RevCtx {
    #[allow(
        unused_mut,
        unused_parens,
        unused_labels,
        unreachable_code,
        unused_assignments
    )]
    fn strip_casts(&mut self, mut s: String) -> String {
        'sw52: {
            match self.lang.as_str() {
                "php" => {
                    s = strip_php_casts(&s);
                }
                "java" | "csharp" | "c" | "cpp" => {
                    s = replace_outside(&s.clone(), "\\((?:int|long|double|float|bool|boolean|char|String|string|object|Object|auto|size_t|unsigned|short|byte)\\)\\s*", "");
                }
                "rust" | "kotlin" | "swift" => {
                    s = replace_outside(
                        &s.clone(),
                        "\\s+as\\s+[\\w:<>\\[\\], ?&]+?([,\\)\\]\\}]|$)",
                        "$1",
                    );
                    s = replace_outside(&s.clone(), "!!", "");
                }
                "typescript" => {
                    s = replace_outside(
                        &s.clone(),
                        "\\s+as\\s+[\\w<>\\[\\]| ]+?([,\\)\\]\\};]|$)",
                        "$1",
                    );
                }
                _ => {}
            }
        }
        // 💡 Rust の参照・借用は部分集合では値そのものとして扱う
        if (self.lang.clone() == "rust") {
            s = replace_outside(&s.clone(), "&mut\\s+", "");
            s = replace_outside(&s.clone(), "&(\\w+)", "$1");
            s = replace_outside(&s.clone(), "&(\\()", "$1");
        }
        return s.clone();
        Default::default()
    }
}

// 💡 normalizeNumbers は UniLang が読めない数値リテラルを通常形へ直す
#[allow(
    unused_mut,
    unused_parens,
    unused_labels,
    unreachable_code,
    unused_assignments
)]
fn normalize_numbers(mut s: String) -> String {
    s = replace_outside_func(&s.clone(), HEX_NUM_RE, |m: &str| {
        let mut parts = re_captures(HEX_NUM_RE, m);
        let (mut v, mut err) = split_result(parse_int_radix(
            &(replace_all_str(&(parts.clone()[1_usize].clone()), "_", "")),
            16,
        ));
        if err.clone().is_some() {
            return m.to_string();
        }
        v.to_string()
    });
    s = replace_outside_func(&s.clone(), BIN_NUM_RE, |m: &str| {
        let mut parts = re_captures(BIN_NUM_RE, m);
        let (mut v, mut err) = split_result(parse_int_radix(
            &(replace_all_str(&(parts.clone()[1_usize].clone()), "_", "")),
            2,
        ));
        if err.clone().is_some() {
            return m.to_string();
        }
        v.to_string()
    });
    s = replace_outside_func(&s.clone(), EXP_NUM_RE, |m: &str| {
        let (mut v, mut err) = split_result(parse_float(m));
        if err.clone().is_some() {
            return m.to_string();
        }
        format_float_f(v)
    });
    s = replace_outside(&s.clone(), SUFFIX_NUM_RE, "$1");
    'lp53: while re_match(UNDER_NUM_RE, &s.clone()) {
        s = replace_outside(&s.clone(), UNDER_NUM_RE, "$1$2");
    }
    return s.clone();
    Default::default()
}

// 💡 replaceOutsideFunc は文字列外で関数置換する
#[allow(
    unused_mut,
    unused_parens,
    unused_labels,
    unreachable_code,
    unused_assignments
)]
fn replace_outside_func(s: &str, re: &str, fn_: impl Fn(&str) -> String) -> String {
    let mut out: Vec<u8> = Vec::new();
    let mut i = 0;
    'lp54: while (i < (s.len() as i64)) {
        if (((byte_at(s, i) == b'"') || (byte_at(s, i) == b'\'')) || (byte_at(s, i) == b'`')) {
            let mut j = (i + 1);
            'lp55: while ((j < (s.len() as i64)) && (byte_at(s, j) != byte_at(s, i))) {
                if (byte_at(s, j) == b'\\') {
                    j += 1;
                }
                j += 1;
            }
            if (j < (s.len() as i64)) {
                j += 1;
            }
            out.extend_from_slice((slice_str(s, i, j)).as_bytes());
            i = j;
            continue 'lp54;
        }
        let mut j = i;
        'lp56: while ((((j < (s.len() as i64)) && (byte_at(s, j) != b'"'))
            && (byte_at(s, j) != b'\''))
            && (byte_at(s, j) != b'`'))
        {
            j += 1;
        }
        out.extend_from_slice((re_replace_all_func(re, &(slice_str(s, i, j)), &fn_)).as_bytes());
        i = j;
    }
    return String::from_utf8_lossy(&out).into_owned();
    Default::default()
}

// 💡 convertDictBrackets は ["k": v] / ["k" => v] 形式を辞書リテラルへ直す
#[allow(
    unused_mut,
    unused_parens,
    unused_labels,
    unreachable_code,
    unused_assignments
)]
fn convert_dict_brackets(mut s: String) -> String {
    let mut iter = 0;
    'lp57: loop {
        if !(iter < 16) {
            break;
        }
        let mut changed = false;
        let mut i = 0;
        'lp58: loop {
            if !(i < (s.clone().len() as i64)) {
                break;
            }
            if ((byte_at(&s.clone(), i) == b'"') || (byte_at(&s.clone(), i) == b'\'')) {
                let mut q = byte_at(&s.clone(), i);
                i += 1;
                'lp59: while ((i < (s.clone().len() as i64)) && (byte_at(&s.clone(), i) != q)) {
                    if (byte_at(&s.clone(), i) == b'\\') {
                        i += 1;
                    }
                    i += 1;
                }
                i += 1;
                continue 'lp58;
            }
            if (byte_at(&s.clone(), i) != b'[') {
                i += 1;
                continue 'lp58;
            }
            let mut end = matching_close(&s.clone(), i);
            if (end < 0) {
                return s.clone();
            }
            let mut inner = slice_str(&s.clone(), (i + 1), end);
            // 💡 添字参照 xs[0] や空リストは対象外
            let mut trimmed = trim_space(&inner.clone());
            if ((trimmed.clone() == "")
                || (!(trimmed.clone().starts_with("\"") || trimmed.clone().starts_with("'"))))
            {
                i += 1;
                continue 'lp58;
            }
            let mut parts = split_top(&inner.clone(), b',');
            let mut is_dict = ((parts.clone().len() as i64) > 0);
            let mut pairs: Vec<String> = Vec::new();
            'lp60: for p in parts.clone().into_iter() {
                let mut p = p;
                let (mut k, mut v, mut ok) = split_dict_pair(&p.clone());
                if (!ok) {
                    is_dict = false;
                    break 'lp60;
                }
                pairs.push((k.clone() + ": ") + &v.clone());
            }
            if (!is_dict) {
                i += 1;
                continue 'lp58;
            }
            s = ((((slice_to(&s.clone(), i) + "{") + &((pairs).join(", "))) + "}")
                + &(slice_from(&s.clone(), (end + 1))));
            changed = true;
            break 'lp58;
            i += 1;
        }
        if (!changed) {
            return s.clone();
        }
        iter += 1;
    }
    return s.clone();
    Default::default()
}

// 💡 splitDictPair は "k": v / "k" => v を分ける
#[allow(
    unused_mut,
    unused_parens,
    unused_labels,
    unreachable_code,
    unused_assignments
)]
fn split_dict_pair(p: &str) -> (String, String, bool) {
    let mut depth = 0;
    let mut i = 0;
    'lp61: loop {
        if !(i < (p.len() as i64)) {
            break;
        }
        let mut c = byte_at(p, i);
        if ((c == b'"') || (c == b'\'')) {
            i += 1;
            'lp62: while ((i < (p.len() as i64)) && (byte_at(p, i) != c)) {
                if (byte_at(p, i) == b'\\') {
                    i += 1;
                }
                i += 1;
            }
            i += 1;
            continue 'lp61;
        }
        'sw63: {
            match c {
                b'(' | b'[' | b'{' => {
                    depth += 1;
                }
                b')' | b']' | b'}' => {
                    depth -= 1;
                }
                _ => {
                    if (((depth == 0) && (c == b':'))
                        && (((i + 1) >= (p.len() as i64)) || (byte_at(p, (i + 1)) != b':')))
                    {
                        return (
                            trim_space(&(slice_to(p, i))),
                            trim_space(&(slice_from(p, (i + 1)))),
                            true,
                        );
                    }
                    if ((depth == 0) && (slice_from(p, i)).starts_with("=>")) {
                        return (
                            trim_space(&(slice_to(p, i))),
                            trim_space(&(slice_from(p, (i + 2)))),
                            true,
                        );
                    }
                }
            }
        }
        i += 1;
    }
    return ("".to_string(), "".to_string(), false);
    Default::default()
}

// 💡 rewriteBareFields はクラス内の暗黙 this 参照（フィールド・メソッド）を補う
impl RevCtx {
    #[allow(
        unused_mut,
        unused_parens,
        unused_labels,
        unreachable_code,
        unused_assignments
    )]
    fn rewrite_bare_fields(&mut self, s: &str) -> String {
        'sw64: {
            match self.lang.as_str() {
                "java" | "csharp" | "kotlin" | "swift" | "cpp" => {}
                _ => {
                    return s.to_string();
                }
            }
        }
        if ((self.class_stack.len() as i64) == 0) {
            return s.to_string();
        }
        let mut cls = self.class_stack[((self.class_stack.len() as i64) - 1) as usize].clone();
        // 💡 メソッド本体内（クラス直下より深い）でのみ対象にする
        if (self.depth <= (cls.clone().depth_before + 1)) {
            return s.to_string();
        }
        let mut fields = self
            .class_fields
            .get(&(cls.clone().name.clone()))
            .cloned()
            .unwrap_or_default();
        let mut methods = self
            .class_methods
            .get(&(cls.clone().name.clone()))
            .cloned()
            .unwrap_or_default();
        if (((fields.clone().len() as i64) == 0) && ((methods.clone().len() as i64) == 0)) {
            return s.to_string();
        }
        let mut locals: HashMap<String, bool> = HashMap::new();
        if ((self.fn_scopes.len() as i64) > 0) {
            locals = self.fn_scopes[((self.fn_scopes.len() as i64) - 1) as usize]
                .clone()
                .names
                .clone();
        }
        let mut out: Vec<u8> = Vec::new();
        let mut i = 0;
        'lp65: while (i < (s.len() as i64)) {
            let mut ch = byte_at(s, i);
            if ((ch == b'"') || (ch == b'\'')) {
                let mut j = (i + 1);
                'lp66: while ((j < (s.len() as i64)) && (byte_at(s, j) != ch)) {
                    if (byte_at(s, j) == b'\\') {
                        j += 1;
                    }
                    j += 1;
                }
                if (j < (s.len() as i64)) {
                    j += 1;
                }
                out.extend_from_slice((slice_str(s, i, j)).as_bytes());
                i = j;
                continue 'lp65;
            }
            if is_ident_start(ch) {
                let mut j = i;
                'lp67: while ((j < (s.len() as i64))
                    && (is_ident_start(byte_at(s, j))
                        || ((byte_at(s, j) >= b'0') && (byte_at(s, j) <= b'9'))))
                {
                    j += 1;
                }
                let mut name = slice_str(s, i, j);
                // 💡 直前が . の場合はメンバー参照として扱わない
                let mut prev = 0_u8;
                if ((out.len() as i64) > 0) {
                    let mut t = String::from_utf8_lossy(&out).into_owned();
                    let mut k = ((t.clone().len() as i64) - 1);
                    'lp68: loop {
                        if !(k >= 0) {
                            break;
                        }
                        if (byte_at(&t.clone(), k) != b' ') {
                            prev = byte_at(&t.clone(), k);
                            break 'lp68;
                        }
                        k -= 1;
                    }
                }
                let mut next = 0_u8;
                let mut k = j;
                'lp69: loop {
                    if !(k < (s.len() as i64)) {
                        break;
                    }
                    if (byte_at(s, k) != b' ') {
                        next = byte_at(s, k);
                        break 'lp69;
                    }
                    k += 1;
                }
                let mut is_local = (!locals.clone().is_empty()
                    && locals.get(&(name.clone())).copied().unwrap_or(false));
                if ((((prev != b'.') && (!is_local)) && (name.clone() != "this"))
                    && (name.clone() != "super"))
                {
                    let is_method = next == b'(' && methods.get(&name).copied().unwrap_or(false);
                    let is_field =
                        next != b'(' && next != b':' && fields.get(&name).copied().unwrap_or(false);
                    if is_method || is_field {
                        out.extend_from_slice(b"this.");
                    }
                }
                out.extend_from_slice(name.clone().as_bytes());
                i = j;
                continue 'lp65;
            }
            out.push(ch);
            i += 1;
        }
        return String::from_utf8_lossy(&out).into_owned();
        Default::default()
    }
}

// 💡 checkExprUnsupported は範囲外の式構文を明示エラーにする
impl RevCtx {
    #[allow(
        unused_mut,
        unused_parens,
        unused_labels,
        unreachable_code,
        unused_assignments
    )]
    fn check_expr_unsupported(&mut self, s: &str) -> Result<(), String> {
        let mut checks: Vec<(String, String)> = vec![
            ("=>".to_string(), "アロー関数・ラムダ".to_string()),
            ("?.".to_string(), "オプショナルチェーン".to_string()),
            ("??".to_string(), "null合体演算子".to_string()),
            ("?:".to_string(), "エルビス演算子".to_string()),
            ("...".to_string(), "スプレッド・可変長".to_string()),
            ("::".to_string(), "スコープ解決（::）".to_string()),
            ("->".to_string(), "アロー演算子".to_string()),
            ("<<".to_string(), "シフト演算子".to_string()),
            (">>".to_string(), "シフト演算子".to_string()),
            ("**".to_string(), "べき乗演算子".to_string()),
            ("instanceof".to_string(), "instanceof".to_string()),
            ("typeof".to_string(), "typeof".to_string()),
        ];
        'lp70: for ch in checks.clone().into_iter() {
            let mut ch = ch;
            if contains_outside(s, &(ch.0.clone())) {
                // 💡 >> はジェネリクスの閉じ括弧の連続があり得るため単独では弾かない
                if (ch.0.clone() == ">>") {
                    continue 'lp70;
                }
                return Err(self.errf(format!("{} は未対応です: {}", ch.1.clone(), s)));
            }
        }
        // 💡 三項演算子（? を含み、辞書の ? ではないもの）
        if contains_outside(s, "?") {
            return Err(self.errf(format!("三項演算子・オプショナル型は未対応です: {}", s)));
        }
        if contains_outside(s, "`") {
            return Err(self.errf(format!("テンプレートリテラルは未対応です: {}", s)));
        }
        return Ok(());
        Ok(())
    }
}

// 💡 formatCall は printf/println! 形式の書式文字列を print 引数へ変換する
#[allow(
    unused_mut,
    unused_parens,
    unused_labels,
    unreachable_code,
    unused_assignments
)]
fn format_call(args: &[String]) -> (String, bool) {
    if ((args.len() as i64) == 0) {
        return ("print(\"\")".to_string(), true);
    }
    let mut fmt_str = trim_space(&(args[0_usize].clone()));
    if (((fmt_str.clone().len() as i64) < 2) || (byte_at(&fmt_str.clone(), 0) != b'"')) {
        return ("".to_string(), false);
    }
    let (mut unq, mut err) = split_result(go_unquote(&fmt_str.clone()));
    if err.clone().is_some() {
        return ("".to_string(), false);
    }
    let mut rest = args[1_usize..].to_vec();
    // 💡 書式指定子を順に引数へ割り当てる
    let mut parts: Vec<String> = Vec::new();
    let mut arg_idx = 0;
    let mut lit = "".to_string();
    let mut i = 0;
    'lp71: loop {
        if !(i < (unq.clone().len() as i64)) {
            break;
        }
        if ((byte_at(&unq.clone(), i) == b'%') && ((i + 1) < (unq.clone().len() as i64))) {
            let mut j = (i + 1);
            'lp72: while ((j < (unq.clone().len() as i64))
                && ("-+ #0123456789.*").contains(byte_at(&unq.clone(), j) as char))
            {
                j += 1;
            }
            if ((j < (unq.clone().len() as i64))
                && ("difsgcuxXoeEgGp").contains(byte_at(&unq.clone(), j) as char))
            {
                if (byte_at(&unq.clone(), j) == b'%') {
                    lit.push('%');
                    i = j;
                    i += 1;
                    continue 'lp71;
                }
                if (arg_idx >= (rest.len() as i64)) {
                    return ("".to_string(), false);
                }
                if !lit.is_empty() {
                    parts.push(go_quote(&lit));
                    lit = String::new();
                }
                parts.push(("str(".to_string() + &(rest[(arg_idx) as usize].clone())) + ")");
                arg_idx += 1;
                i = j;
                i += 1;
                continue 'lp71;
            }
            if (byte_at(&unq.clone(), (i + 1)) == b'%') {
                lit.push('%');
                i += 1;
                i += 1;
                continue 'lp71;
            }
        }
        if (((byte_at(&unq.clone(), i) == b'{') && ((i + 1) < (unq.clone().len() as i64)))
            && (byte_at(&unq.clone(), (i + 1)) == b'}'))
        {
            if (arg_idx >= (rest.len() as i64)) {
                return ("".to_string(), false);
            }
            if !lit.is_empty() {
                parts.push(go_quote(&lit));
                lit = String::new();
            }
            parts.push(("str(".to_string() + &(rest[(arg_idx) as usize].clone())) + ")");
            arg_idx += 1;
            i += 1;
            i += 1;
            continue 'lp71;
        }
        lit.push(byte_at(&unq.clone(), i) as char);
        i += 1;
    }
    if !lit.is_empty() {
        parts.push(go_quote(&lit));
        lit = String::new();
    }
    // 💡 末尾の改行は print が付けるため落とす
    if ((parts.clone().len() as i64) > 0) {
        let mut last = parts.clone()[((parts.clone().len() as i64) - 1) as usize].clone();
        if last.clone().starts_with("\"") {
            let (mut v, mut err) = split_result(go_unquote(&last.clone()));
            if err.clone().is_none() {
                v = trim_suffix(&v.clone(), "\n");
                if (v.clone() == "") {
                    parts.truncate(parts.len() - 1);
                } else {
                    let __t1 = ((parts.clone().len() as i64) - 1) as usize;
                    parts[__t1] = go_quote(&v.clone());
                }
            }
        }
    }
    if ((parts.clone().len() as i64) == 0) {
        return ("print(\"\")".to_string(), true);
    }
    if ((parts.clone().len() as i64) == 1) {
        // 💡 str(x) 単独は print(x) と同じ表示になる
        if ((parts.clone()[0_usize].clone()).starts_with("str(")
            && (parts.clone()[0_usize].clone()).ends_with(")"))
        {
            return (
                (("print(".to_string()
                    + &(slice_str(
                        &(parts.clone()[0_usize].clone()),
                        4,
                        ((parts.clone()[0_usize].clone().len() as i64) - 1),
                    )))
                    + ")"),
                true,
            );
        }
        return (
            (("print(".to_string() + &(parts.clone()[0_usize].clone())) + ")"),
            true,
        );
    }
    return (
        (("print(".to_string() + &((parts).join(" + "))) + ")"),
        true,
    );
    Default::default()
}

// 💡 dictFromPairs はキー・値の交互引数から辞書リテラルを作る
#[allow(
    unused_mut,
    unused_parens,
    unused_labels,
    unreachable_code,
    unused_assignments
)]
fn dict_from_pairs(args: &[String]) -> (String, bool) {
    if (((args.len() as i64) % 2) != 0) {
        return ("".to_string(), false);
    }
    let mut pairs: Vec<String> = Vec::new();
    let mut i = 0;
    'lp73: loop {
        if !(i < (args.len() as i64)) {
            break;
        }
        let mut k = trim_space(&(args[(i) as usize].clone()));
        k = trim_suffix(&k.clone(), ".to_string()");
        let mut m = re_captures("^str\\((\".*\")\\)$", &k.clone());
        if !m.clone().is_empty() {
            k = m.clone()[1_usize].clone();
        }
        pairs.push((k.clone() + ": ") + &(args[(i + 1) as usize].clone()));
        i += 2;
    }
    return ((("{".to_string() + &((pairs).join(", "))) + "}"), true);
    Default::default()
}

// 💡 callHandler は組み込み相当と生成ヘルパーの呼び出しを UniLang へ戻す
impl RevCtx {
    #[allow(
        unused_mut,
        unused_parens,
        unused_labels,
        unreachable_code,
        unused_assignments
    )]
    fn call_handler(
        &mut self,
        name: &str,
        mut args: Vec<String>,
    ) -> Result<(String, bool), String> {
        // 💡 生成コードのヘルパー（前置部検出時のみ）
        if self.generated {
            let mut bin_ops: HashMap<String, String> = [
                ("add".to_string(), "+".to_string()),
                ("Add".to_string(), "+".to_string()),
                ("uniAdd".to_string(), "+".to_string()),
                ("uni_add".to_string(), "+".to_string()),
                ("sub".to_string(), "-".to_string()),
                ("Sub".to_string(), "-".to_string()),
                ("uniSub".to_string(), "-".to_string()),
                ("mul".to_string(), "*".to_string()),
                ("Mul".to_string(), "*".to_string()),
                ("uniMul".to_string(), "*".to_string()),
                ("div".to_string(), "/".to_string()),
                ("Div".to_string(), "/".to_string()),
                ("uniDiv".to_string(), "/".to_string()),
                ("modv".to_string(), "%".to_string()),
                ("Mod".to_string(), "%".to_string()),
                ("uniMod".to_string(), "%".to_string()),
                ("eq".to_string(), "==".to_string()),
                ("Eq".to_string(), "==".to_string()),
                ("uniEq".to_string(), "==".to_string()),
                ("ne".to_string(), "!=".to_string()),
                ("Ne".to_string(), "!=".to_string()),
                ("uniNe".to_string(), "!=".to_string()),
                ("lt".to_string(), "<".to_string()),
                ("Lt".to_string(), "<".to_string()),
                ("uniLt".to_string(), "<".to_string()),
                ("le".to_string(), "<=".to_string()),
                ("Le".to_string(), "<=".to_string()),
                ("uniLe".to_string(), "<=".to_string()),
                ("gt".to_string(), ">".to_string()),
                ("Gt".to_string(), ">".to_string()),
                ("uniGt".to_string(), ">".to_string()),
                ("ge".to_string(), ">=".to_string()),
                ("Ge".to_string(), ">=".to_string()),
                ("uniGe".to_string(), ">=".to_string()),
            ]
            .into_iter()
            .collect();
            let (mut op, mut ok) = match bin_ops.get(name) {
                Some(v) => (v.clone(), true),
                None => (String::new(), false),
            };
            if (ok && ((args.clone().len() as i64) == 2)) {
                return Ok((
                    (((((("(".to_string() + &(args.clone()[0_usize].clone())) + " ")
                        + &op.clone())
                        + " ")
                        + &(args.clone()[1_usize].clone()))
                        + ")"),
                    true,
                ));
            }
            'sw74: {
                match name {
                    "uniCheckType" | "UniCheckType" | "uni_check_type" => {
                        if !args.is_empty() {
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
                                    for key in self.dispatch.keys() {
                                        if key.starts_with(&format!("{}.", base)) {
                                            return Ok((args[0].clone(), true));
                                        }
                                    }
                                }
                            }
                            return Ok((format!("uniCheckType({})", args.join(", ")), true));
                        }
                    }
                    "uniCallMember" => {
                        if args.len() >= 3 {
                            let mut rest = args[2..].to_vec();
                            if rest.len() == 1 {
                                let a = rest[0].trim().to_string();
                                if (a.starts_with('[') && a.ends_with(']'))
                                    || (a.starts_with('{') && a.ends_with('}'))
                                {
                                    let inner = a[1..a.len() - 1].trim().to_string();
                                    rest = if inner.is_empty() {
                                        Vec::new()
                                    } else {
                                        split_top(&inner, b',')
                                    };
                                }
                            }
                            let mut dargs = vec![args[0].clone(), args[1].clone()];
                            dargs.extend(rest);
                            return self.resolve_dispatch(&dargs);
                        }
                    }
                    "neg" | "Neg" | "uniNeg" => {
                        if ((args.clone().len() as i64) == 1) {
                            return Ok((
                                (("(-".to_string() + &(args.clone()[0_usize].clone())) + ")"),
                                true,
                            ));
                        }
                    }
                    "printv" | "uniPrint" | "uni_print" | "Print" => {
                        // 💡 C 生成は uniPrint(個数, ...)、Rust は printv(vec![...])、
                        // C++ は uniPrint({ ... }) 形式
                        if ((self.lang.clone() == "c") && ((args.clone().len() as i64) >= 1)) {
                            args = args.clone()[1_usize..].to_vec();
                        }
                        // 💡 リスト引数を包んだ形は Rust printv / C++ uniPrint({ ... }) のみ。
                        // 💡 uni_print([1, 2]) のリストは値そのものなので展開しない
                        if ((args.clone().len() as i64) == 1)
                            && (name == "printv" || self.lang == "cpp")
                        {
                            let mut a = trim_space(&(args.clone()[0_usize].clone()));
                            if (a.clone().starts_with("[") && a.clone().ends_with("]")) {
                                let mut inner = trim_space(
                                    &(slice_str(&a.clone(), 1, ((a.clone().len() as i64) - 1))),
                                );
                                if (inner.clone() == "") {
                                    return Ok(("print(\"\")".to_string(), true));
                                }
                                return Ok(((("print(".to_string() + &inner.clone()) + ")"), true));
                            }
                            if (a.clone().starts_with("{") && a.clone().ends_with("}")) {
                                return Ok((
                                    (("print(".to_string()
                                        + &(trim_space(
                                            &(slice_str(
                                                &a.clone(),
                                                1,
                                                ((a.clone().len() as i64) - 1),
                                            )),
                                        )))
                                        + ")"),
                                    true,
                                ));
                            }
                        }
                        return Ok(((("print(".to_string() + &(args.join(", "))) + ")"), true));
                    }
                    "lenv" | "Len" | "uniLen" | "uni_len" => {
                        if ((args.clone().len() as i64) == 1) {
                            return Ok((
                                (("len(".to_string() + &(args.clone()[0_usize].clone())) + ")"),
                                true,
                            ));
                        }
                    }
                    "rangev" | "Range" | "uniRange" => {
                        if ((args.clone().len() as i64) == 1) {
                            return Ok((
                                (("range(".to_string() + &(args.clone()[0_usize].clone())) + ")"),
                                true,
                            ));
                        }
                    }
                    "strv" | "Str" | "uniStrV" | "s" | "S" | "uniStr" | "uniToStr" | "uni_str" => {
                        if args.len() == 1 {
                            let mut a = trim_suffix(
                                &trim_prefix(&trim_space(&args[0]), "&"),
                                ".to_string()",
                            );
                            if a.starts_with("V::Str(") {
                                a = trim_suffix(&trim_prefix(&a, "V::Str("), ")");
                                a = trim_suffix(&a, ".to_string()");
                            }
                            if a.starts_with('"') {
                                return Ok((a, true));
                            }
                            return Ok((format!("str({})", a), true));
                        }
                    }
                    "uni_task_str" | "uniTaskStr" | "UniTaskStr" => {
                        if args.len() == 1 {
                            return Ok((args[0].clone(), true));
                        }
                    }
                    "uniAwait" | "UniAwait" | "uni_await" => {
                        if ((args.clone().len() as i64) == 1) {
                            return Ok((
                                ("await ".to_string() + &(args.clone()[0_usize].clone())),
                                true,
                            ));
                        }
                    }
                    "intv" | "Int" | "uniInt" => {
                        if ((args.clone().len() as i64) == 1) {
                            return Ok((
                                (("int(".to_string() + &(args.clone()[0_usize].clone())) + ")"),
                                true,
                            ));
                        }
                    }
                    "pushv" | "Push" | "uniPush" => {
                        if ((args.clone().len() as i64) == 2) {
                            return Ok((
                                (((("push(".to_string() + &(args.clone()[0_usize].clone()))
                                    + ", ")
                                    + &(args.clone()[1_usize].clone()))
                                    + ")"),
                                true,
                            ));
                        }
                    }
                    "index" | "Index" | "uniGet" => {
                        if ((args.clone().len() as i64) == 2) {
                            return Ok((
                                (((args.clone()[0_usize].clone() + "[")
                                    + &(args.clone()[1_usize].clone()))
                                    + "]"),
                                true,
                            ));
                        }
                    }
                    "setindex" | "SetIndex" | "uniSet" => {
                        if ((args.clone().len() as i64) == 3) {
                            return Ok((
                                ((((args.clone()[0_usize].clone() + "[")
                                    + &(args.clone()[1_usize].clone()))
                                    + "] = ")
                                    + &(args.clone()[2_usize].clone())),
                                true,
                            ));
                        }
                    }
                    "truthy"
                    | "Truthy"
                    | "uniTruthy"
                    | "num"
                    | "Num"
                    | "uniNum"
                    | "list"
                    | "uniList"
                    | "vnum"
                    | "vstr"
                    | "vbool"
                    | "V::Num"
                    | "V::Str"
                    | "V::Bool"
                    | "V::List"
                    | "V::Dict"
                    | "std::rc::Rc::new"
                    | "std::cell::RefCell::new"
                    | "String::from"
                    | "UniList"
                    | "UniDict" => {
                        if ((args.clone().len() as i64) == 1) {
                            return Ok((
                                trim_prefix(&(trim_space(&(args.clone()[0_usize].clone()))), "&"),
                                true,
                            ));
                        }
                    }
                    "vnull" | "V::Null" | "V" => {
                        return Ok(("null".to_string(), true));
                    }
                    "vec!" => {
                        return Ok(((("[".to_string() + &(args.join(", "))) + "]"), true));
                    }
                    "ListLit" => {
                        return Ok(((("[".to_string() + &(args.join(", "))) + "]"), true));
                    }
                    "dictOf" | "DictOf" => {
                        let (mut d, mut ok) = dict_from_pairs(&args.clone());
                        if ok {
                            return Ok((d.clone(), true));
                        }
                    }
                    "vdict" => {
                        // 💡 C: vdict(個数, "k", v, ...) / C++: vdict({{"k", v}, ...})
                        if ((self.lang.clone() == "c") && ((args.clone().len() as i64) >= 1)) {
                            let (mut d, mut ok) = dict_from_pairs(&args.clone()[1_usize..]);
                            if ok {
                                return Ok((d.clone(), true));
                            }
                        }
                        if ((args.clone().len() as i64) == 1) {
                            let mut a = trim_space(&(args.clone()[0_usize].clone()));
                            if (a.clone().starts_with("{") && a.clone().ends_with("}")) {
                                let mut inner = trim_space(
                                    &(slice_str(&a.clone(), 1, ((a.clone().len() as i64) - 1))),
                                );
                                if (inner.clone() == "") {
                                    return Ok(("{}".to_string(), true));
                                }
                                let mut pairs: Vec<String> = Vec::new();
                                'lp75: for p in split_top(&inner.clone(), b',').into_iter() {
                                    let mut p = p;
                                    p = trim_space(&p.clone());
                                    if (p.clone().starts_with("{") && p.clone().ends_with("}")) {
                                        let mut kv = split_top(
                                            &(slice_str(
                                                &p.clone(),
                                                1,
                                                ((p.clone().len() as i64) - 1),
                                            )),
                                            b',',
                                        );
                                        if ((kv.clone().len() as i64) == 2) {
                                            pairs.push(
                                                ((kv.clone()[0_usize].clone() + ": ")
                                                    + &(kv.clone()[1_usize].clone())),
                                            );
                                            continue 'lp75;
                                        }
                                    }
                                    return Ok(("".to_string(), false));
                                }
                                return Ok((
                                    (("{".to_string() + &((pairs).join(", "))) + "}"),
                                    true,
                                ));
                            }
                        }
                    }
                    "vlist" => {
                        if ((self.lang.clone() == "c") && ((args.clone().len() as i64) >= 1)) {
                            return Ok((
                                (("[".to_string()
                                    + &((args.clone()[1_usize..].to_vec()).join(", ")))
                                    + "]"),
                                true,
                            ));
                        }
                        if ((args.clone().len() as i64) == 1) {
                            let mut a = trim_space(&(args.clone()[0_usize].clone()));
                            if (a.clone().starts_with("{") && a.clone().ends_with("}")) {
                                return Ok((
                                    (("[".to_string()
                                        + &(trim_space(
                                            &(slice_str(
                                                &a.clone(),
                                                1,
                                                ((a.clone().len() as i64) - 1),
                                            )),
                                        )))
                                        + "]"),
                                    true,
                                ));
                            }
                        }
                        return Ok(((("[".to_string() + &(args.join(", "))) + "]"), true));
                    }
                    "std::collections::BTreeMap::from" => {
                        // 💡 [("k", v), ...] 形式のタプル列を辞書へ戻す
                        if ((args.clone().len() as i64) == 1) {
                            let mut a = trim_space(&(args.clone()[0_usize].clone()));
                            if (a.clone().starts_with("[") && a.clone().ends_with("]")) {
                                let mut inner = trim_space(
                                    &(slice_str(&a.clone(), 1, ((a.clone().len() as i64) - 1))),
                                );
                                if (inner.clone() == "") {
                                    return Ok(("{}".to_string(), true));
                                }
                                let mut flat: Vec<String> = Vec::new();
                                'lp76: for p in split_top(&inner.clone(), b',').into_iter() {
                                    let mut p = p;
                                    p = trim_space(&p.clone());
                                    if (p.clone().starts_with("(") && p.clone().ends_with(")")) {
                                        let mut kv = split_top(
                                            &(slice_str(
                                                &p.clone(),
                                                1,
                                                ((p.clone().len() as i64) - 1),
                                            )),
                                            b',',
                                        );
                                        if ((kv.clone().len() as i64) == 2) {
                                            flat.push(kv.clone()[0_usize].clone());
                                            flat.push(kv.clone()[1_usize].clone());
                                            continue 'lp76;
                                        }
                                    }
                                    return Ok(("".to_string(), false));
                                }
                                let (mut d, mut ok) = dict_from_pairs(&flat.clone());
                                if ok {
                                    return Ok((d.clone(), true));
                                }
                            }
                        }
                    }
                    "uni_call_method" | "callMethod" | "CallMethod" | "uniCallMethod" => {
                        return self.resolve_dispatch(&args.clone());
                    }
                    "uniThrow" => {
                        if ((args.clone().len() as i64) == 1) {
                            return Ok((
                                ("throw ".to_string() + &(args.clone()[0_usize].clone())),
                                true,
                            ));
                        }
                    }
                    "panic!" => {
                        // 💡 文としての panic! は throw へ（式中でも throw 文として出す）
                        if ((args.clone().len() as i64) >= 1) {
                            // 💡 panic!("{}", s(&x)) 形式は x を投げる
                            if ((args.clone().len() as i64) == 2) {
                                return Ok((
                                    ("throw ".to_string()
                                        + &(unwrap_str_call(args.clone()[1_usize].clone()))),
                                    true,
                                ));
                            }
                            return Ok((
                                ("throw ".to_string() + &(args.clone()[0_usize].clone())),
                                true,
                            ));
                        }
                    }
                    "format!" => {
                        let (mut v, mut ok) = format_call(&args.clone());
                        if ok {
                            // 💡 print(...) を連結式へ戻す
                            let mut inner = slice_str(
                                &v.clone(),
                                ("print(".len() as i64),
                                ((v.clone().len() as i64) - 1),
                            );
                            return Ok((inner.clone(), true));
                        }
                    }
                    _ => {}
                }
            }
        }
        // 💡 各言語の組み込み相当
        'sw77: {
            match name {
                "console.log"
                | "System.out.println"
                | "System.out.print"
                | "Console.WriteLine"
                | "Console.Write"
                | "System.Console.WriteLine"
                | "System.Console.Write"
                | "println"
                | "print" => {
                    if ((self.lang.clone() == "c") || (self.lang.clone() == "cpp")) {
                        break 'sw77;
                    }
                    return Ok(((("print(".to_string() + &(args.join(", "))) + ")"), true));
                }
                "println!" | "print!" => {
                    let (mut v, mut ok) = format_call(&args.clone());
                    if ok {
                        return Ok((v.clone(), true));
                    }
                    return Err(self.errf("println! の書式が未対応です".to_string()));
                }
                "printf" | "sprintf" => {
                    if (name == "sprintf") {
                        return Err(self.errf("sprintf は未対応です".to_string()));
                    }
                    let (mut v, mut ok) = format_call(&args.clone());
                    if ok {
                        return Ok((v.clone(), true));
                    }
                    return Err(self.errf("printf の書式が未対応です".to_string()));
                }
                "puts" => {
                    if ((args.clone().len() as i64) == 1) {
                        return Ok((
                            (("print(".to_string() + &(args.clone()[0_usize].clone())) + ")"),
                            true,
                        ));
                    }
                    return Ok(((("print(".to_string() + &(args.join(", "))) + ")"), true));
                }
                "count" | "strlen" | "len" => {
                    if (((args.clone().len() as i64) == 1) && (self.lang.clone() != "rust")) {
                        return Ok((
                            (("len(".to_string() + &(args.clone()[0_usize].clone())) + ")"),
                            true,
                        ));
                    }
                }
                "String" | "str" | "String.valueOf" | "std::to_string" | "Convert.ToString" => {
                    if ((args.clone().len() as i64) == 1) {
                        return Ok((
                            (("str(".to_string() + &(args.clone()[0_usize].clone())) + ")"),
                            true,
                        ));
                    }
                }
                "Number" => {
                    if ((args.clone().len() as i64) == 1) {
                        return Ok((args.clone()[0_usize].clone(), true));
                    }
                }
                "Math.trunc" | "Math.floor" | "int" | "Int" | "Integer.parseInt"
                | "Double.parseDouble" | "int.Parse" | "double.Parse" | "std::stoi" => {
                    if ((args.clone().len() as i64) == 1) {
                        return Ok((
                            (("int(".to_string() + &(args.clone()[0_usize].clone())) + ")"),
                            true,
                        ));
                    }
                }
                "std::stod" => {
                    return Err(self.errf(
                        "std::stod は未対応です（数値化の組み込みがありません）".to_string(),
                    ));
                }
                "listOf" | "mutableListOf" | "arrayOf" | "vec!" | "List.of" | "Arrays.asList" => {
                    return Ok(((("[".to_string() + &(args.join(", "))) + "]"), true));
                }
                "ListOf" => {
                    // 💡 C# 生成の ListOf はリテラルと反復用ラップの両方に使われる
                    if (self.in_for_iter && ((args.clone().len() as i64) == 1)) {
                        return Ok((args.clone()[0_usize].clone(), true));
                    }
                    return Ok(((("[".to_string() + &(args.join(", "))) + "]"), true));
                }
                "mapOf" | "mutableMapOf" | "hashMapOf" => {
                    let mut pairs: Vec<String> = Vec::new();
                    'lp78: for a in args.clone().into_iter() {
                        let mut a = a;
                        let mut kv = split_top_word(&a.clone(), "to");
                        if ((kv.clone().len() as i64) != 2) {
                            return Err(
                                self.errf(format!("mapOf の要素が未対応です: {}", a.clone()))
                            );
                        }
                        pairs.push(
                            ((kv.clone()[0_usize].clone() + ": ") + &(kv.clone()[1_usize].clone())),
                        );
                    }
                    return Ok(((("{".to_string() + &((pairs).join(", "))) + "}"), true));
                }
                "array" => {
                    // 💡 PHP array(...) はリスト/辞書リテラルへ
                    if ((args.clone().len() as i64) > 0) {
                        let (_, _, mut ok) = split_dict_pair(&(args.clone()[0_usize].clone()));
                        if ok {
                            let mut pairs: Vec<String> = Vec::new();
                            'lp79: for a in args.clone().into_iter() {
                                let mut a = a;
                                let (mut k, mut v, mut ok) = split_dict_pair(&a.clone());
                                if (!ok) {
                                    return Err(self.errf(format!(
                                        "array() の要素が未対応です: {}",
                                        a.clone()
                                    )));
                                }
                                pairs.push((k.clone() + ": ") + &v.clone());
                            }
                            return Ok(((("{".to_string() + &((pairs).join(", "))) + "}"), true));
                        }
                    }
                    return Ok(((("[".to_string() + &(args.join(", "))) + "]"), true));
                }
                "array_merge" => {
                    if ((args.clone().len() as i64) == 2) {
                        let mut b = trim_space(&(args.clone()[1_usize].clone()));
                        if (b.clone().starts_with("[") && b.clone().ends_with("]")) {
                            let mut elems = split_top(
                                &(slice_str(&b.clone(), 1, ((b.clone().len() as i64) - 1))),
                                b',',
                            );
                            let mut res = args.clone()[0_usize].clone();
                            'lp80: for e in elems.clone().into_iter() {
                                let mut e = e;
                                if (!trim_space(&e.clone()).is_empty()) {
                                    res = (((("push(".to_string() + &res.clone()) + ", ")
                                        + &e.clone())
                                        + ")");
                                }
                            }
                            return Ok((res.clone(), true));
                        }
                    }
                }
                "range" => {
                    if (((self.lang.clone() == "php") && ((args.clone().len() as i64) == 2))
                        && (trim_space(&(args.clone()[0_usize].clone())) == "0"))
                    {
                        // 💡 foreach (range(0, n - 1) as $i) 生成形
                        let mut hi = trim_space(&(args.clone()[1_usize].clone()));
                        let mut m = re_captures("^(.+?)\\s*-\\s*1$", &hi.clone());
                        if !m.clone().is_empty() {
                            return Ok((
                                (("range(".to_string()
                                    + &(trim_space(&(m.clone()[1_usize].clone()))))
                                    + ")"),
                                true,
                            ));
                        }
                        return Err(self.errf(format!("range(0, {}) は未対応です", hi.clone())));
                    }
                    if ((args.clone().len() as i64) == 1) {
                        return Ok((
                            (("range(".to_string() + &(args.clone()[0_usize].clone())) + ")"),
                            true,
                        ));
                    }
                }
                "Some" => {
                    if ((args.clone().len() as i64) == 1) {
                        return Ok((args.clone()[0_usize].clone(), true));
                    }
                }
                "String::from" => {
                    if ((args.clone().len() as i64) == 1) {
                        return Ok((args.clone()[0_usize].clone(), true));
                    }
                }
                "String::new" => {
                    return Ok(("\"\"".to_string(), true));
                }
                "Vec::new" | "ArrayList" | "HashMap" | "LinkedHashMap" => {
                    return Ok(("".to_string(), false));
                }
                _ => {}
            }
        }
        return Ok(("".to_string(), false));
        Ok(Default::default())
    }
}

// 💡 unwrapStrCall は str(x) の外側を外す
#[allow(
    unused_mut,
    unused_parens,
    unused_labels,
    unreachable_code,
    unused_assignments
)]
fn unwrap_str_call(mut s: String) -> String {
    s = trim_space(&s.clone());
    s = trim_prefix(&s.clone(), "&");
    if (s.clone().starts_with("str(")
        && (matching_close(&s.clone(), 3) == ((s.clone().len() as i64) - 1)))
    {
        return slice_str(&s.clone(), 4, ((s.clone().len() as i64) - 1));
    }
    return s.clone();
    Default::default()
}

// 💡 splitTopWord は単語区切り（to 等）で最上位分割する
#[allow(
    unused_mut,
    unused_parens,
    unused_labels,
    unreachable_code,
    unused_assignments
)]
fn split_top_word(s: &str, word: &str) -> Vec<String> {
    let mut depth = 0;
    let mut i = 0;
    'lp81: loop {
        if !(i < (s.len() as i64)) {
            break;
        }
        let mut c = byte_at(s, i);
        if ((c == b'"') || (c == b'\'')) {
            i += 1;
            'lp82: while ((i < (s.len() as i64)) && (byte_at(s, i) != c)) {
                if (byte_at(s, i) == b'\\') {
                    i += 1;
                }
                i += 1;
            }
            i += 1;
            continue 'lp81;
        }
        'sw83: {
            match c {
                b'(' | b'[' | b'{' => {
                    depth += 1;
                }
                b')' | b']' | b'}' => {
                    depth -= 1;
                }
                _ => {
                    if ((depth == 0)
                        && (slice_from(s, i)).starts_with(&((" ".to_string() + word) + " ")))
                    {
                        return vec![
                            trim_space(&(slice_to(s, i))),
                            trim_space(&(slice_from(s, ((i + (word.len() as i64)) + 2)))),
                        ];
                    }
                }
            }
        }
        i += 1;
    }
    return vec![s.to_string()];
    Default::default()
}

// 💡 resolveDispatch は生成コードのメソッドディスパッチ呼び出しを復元する
impl RevCtx {
    #[allow(
        unused_mut,
        unused_parens,
        unused_labels,
        unreachable_code,
        unused_assignments
    )]
    fn resolve_dispatch(&mut self, args: &[String]) -> Result<(String, bool), String> {
        if ((args.len() as i64) < 2) {
            return Err(self.errf("メソッドディスパッチ呼び出しが不正です".to_string()));
        }
        let mut obj = unwrap_outer(trim_space(&(args[0_usize].clone())));
        obj = trim_suffix(&obj.clone(), ".clone()");
        let mut method_arg = trim_space(&(args[1_usize].clone()));
        method_arg = trim_suffix(&method_arg.clone(), ".to_string()");
        method_arg = unwrap_str_call(method_arg.clone());
        let (mut method, mut err) = split_result(go_unquote(&method_arg.clone()));
        if err.clone().is_some() {
            return Err(
                self.errf("メソッド名が文字列リテラルでないディスパッチは未対応です".to_string())
            );
        }
        let mut rest = args[2_usize..].to_vec();
        if self.lang == "c" && !rest.is_empty() && re_match(r"^\d+$", rest[0].trim()) {
            rest = rest[1..].to_vec();
        } else if rest.len() == 1 {
            let a = rest[0].trim().to_string();
            if (a.starts_with('{') && a.ends_with('}')) || (a.starts_with('[') && a.ends_with(']'))
            {
                let inner = a[1..a.len() - 1].trim().to_string();
                rest = if inner.is_empty() {
                    Vec::new()
                } else {
                    split_top(&inner, b',')
                };
            }
        }
        // 💡 クラスを特定する: コンストラクタ呼び出し / 変数のクラス / 一意なメソッド
        let mut fn_name = "".to_string();
        let mut m = re_captures("^([A-Z]\\w*)\\s*\\(", &obj.clone());
        if !m.clone().is_empty() {
            fn_name = self
                .dispatch
                .get(&((m.clone()[1_usize].clone() + ".") + &method.clone()))
                .cloned()
                .unwrap_or_default();
        }
        if ((fn_name.clone() == "") && re_match(IDENT_RE, &obj.clone())) {
            let (mut cls, mut ok) = match self.var_class.get(&(obj.clone())) {
                Some(v) => (v.clone(), true),
                None => (String::new(), false),
            };
            if ok {
                fn_name = self
                    .dispatch
                    .get(&((cls.clone() + ".") + &method.clone()))
                    .cloned()
                    .unwrap_or_default();
            }
        }
        if fn_name.is_empty() && (obj == "_this" || obj == "this" || obj == "__uniObj") {
            if let Some(scope) = self.fn_scopes.last() {
                if !scope.class_name.is_empty() {
                    fn_name = self
                        .dispatch
                        .get(&format!("{}.{}", scope.class_name, method))
                        .cloned()
                        .unwrap_or_default();
                }
            }
            if fn_name.is_empty() {
                if let Some(cls) = self.class_stack.last() {
                    fn_name = self
                        .dispatch
                        .get(&format!("{}.{}", cls.name, method))
                        .cloned()
                        .unwrap_or_default();
                }
            }
        }
        if (fn_name.clone() == "") {
            let mut cands = self
                .dispatch_by_method
                .get(&(method.clone()))
                .cloned()
                .unwrap_or_default();
            if ((cands.clone().len() as i64) == 1) {
                fn_name = cands.clone()[0_usize].clone();
            }
        }
        if (fn_name.clone() == "") {
            if obj == "__uniObj" {
                return Ok((format!("{}.{}({})", obj, method, rest.join(", ")), true));
            }
            if self
                .dispatch_by_method
                .get(&method)
                .map(|v| v.is_empty())
                .unwrap_or(true)
            {
                return Ok((
                    format!(
                        "uniCallMember({}, {:?}, [{}])",
                        obj,
                        method,
                        rest.join(", ")
                    ),
                    true,
                ));
            }
            return Err(self.errf(format!(
                "メソッド {} のクラスを特定できないため逆変換できません",
                method.clone()
            )));
        }
        let mut all = vec![obj.clone()];
        all.extend(rest);
        return Ok((
            (((fn_name.clone() + "(") + &((all).join(", "))) + ")"),
            true,
        ));
        Ok(Default::default())
    }
}

// 📌 引数・宣言の解析
// 💡 parseParams は各言語の引数列から引数名だけを取り出す
impl RevCtx {
    #[allow(
        unused_mut,
        unused_parens,
        unused_labels,
        unreachable_code,
        unused_assignments
    )]
    fn parse_params(&mut self, mut s: String) -> Result<Vec<String>, String> {
        s = trim_space(&s.clone());
        if ((s.clone() == "") || (s.clone() == "void")) {
            return Ok(Vec::new());
        }
        let mut out: Vec<String> = Vec::new();
        'lp85: for p in split_top(&s.clone(), b',').into_iter() {
            let mut p = p;
            p = trim_space(&p.clone());
            if (p.clone() == "") {
                continue 'lp85;
            }
            let (mut name, mut err) = split_result(self.parse_param(p.clone()));
            if err.clone().is_some() {
                return err.clone().map_or(Ok(Vec::new()), Err);
            }
            if (name.clone() != "") {
                out.push(name.clone());
                self.declared.insert(name.clone(), true);
            }
        }
        return Ok(out.clone());
        Ok(Default::default())
    }
}

impl RevCtx {
    #[allow(
        unused_mut,
        unused_parens,
        unused_labels,
        unreachable_code,
        unused_assignments
    )]
    fn parse_param(&mut self, mut p: String) -> Result<String, String> {
        let mut orig = p.clone();
        // 💡 既定値は UniLang に無いため明示エラー（生成コードには現れない）
        let mut idx = top_level_index(&p.clone(), b'=');
        if ((idx >= 0) && (self.lang.clone() != "c")) {
            // 💡 C の関数ポインタ等は別途弾く
            return Err(self.errf(format!("引数の既定値は未対応です: {}", orig.clone())));
        }
        'sw86: {
            match self.lang.as_str() {
                "typescript" => {
                    // 💡 name: Type / name?: Type
                    if p.clone().starts_with("...") {
                        return Err(self.errf(format!("可変長引数は未対応です: {}", orig.clone())));
                    }
                    let mut name = trim_space(&(split_n_str(&p.clone(), ":", 2)[0_usize].clone()));
                    name = trim_suffix(&name.clone(), "?");
                    name = trim_prefix(&name.clone(), "public ");
                    name = trim_prefix(&name.clone(), "private ");
                    name = trim_prefix(&name.clone(), "readonly ");
                    if (!re_match(IDENT_RE, &name.clone())) {
                        return Err(self.errf(format!("引数が未対応です: {}", orig.clone())));
                    }
                    return Ok(name.clone());
                }
                "php" => {
                    // 💡 Type $name / $name
                    let mut m = re_captures("\\$(\\w+)$", &p.clone());
                    if m.clone().is_empty() {
                        return Err(self.errf(format!("引数が未対応です: {}", orig.clone())));
                    }
                    if (p.clone().contains("&$") || p.clone().contains("...$")) {
                        return Err(
                            self.errf(format!("参照・可変長引数は未対応です: {}", orig.clone()))
                        );
                    }
                    return Ok(m.clone()[1_usize].clone());
                }
                "rust" => {
                    if matches!(p.as_str(), "self" | "&self" | "&mut self" | "mut self") {
                        // 💡 impl メソッドの self は UniLang の this に対応し引数から除く
                        return Ok(String::new());
                    }
                    let mut name = trim_space(&(split_n_str(&p.clone(), ":", 2)[0_usize].clone()));
                    name = trim_prefix(&name.clone(), "mut ");
                    if (!re_match(IDENT_RE, &name.clone())) {
                        return Err(self.errf(format!("引数が未対応です: {}", orig.clone())));
                    }
                    return Ok(name.clone());
                }
                "kotlin" => {
                    if p.clone().starts_with("vararg ") {
                        return Err(self.errf(format!("可変長引数は未対応です: {}", orig.clone())));
                    }
                    let mut name = trim_space(&(split_n_str(&p.clone(), ":", 2)[0_usize].clone()));
                    name = trim_prefix(&name.clone(), "val ");
                    name = trim_prefix(&name.clone(), "var ");
                    if (!re_match(IDENT_RE, &name.clone())) {
                        return Err(self.errf(format!("引数が未対応です: {}", orig.clone())));
                    }
                    return Ok(name.clone());
                }
                "swift" => {
                    // 💡 label name: Type / _ name: Type / name: Type
                    let mut head = trim_space(&(split_n_str(&p.clone(), ":", 2)[0_usize].clone()));
                    let mut fields = fields_str(&head.clone());
                    if ((fields.clone().len() as i64) == 0) {
                        return Err(self.errf(format!("引数が未対応です: {}", orig.clone())));
                    }
                    let mut name =
                        fields.clone()[((fields.clone().len() as i64) - 1) as usize].clone();
                    if (p.clone().contains("...") || p.clone().contains("inout")) {
                        return Err(
                            self.errf(format!("可変長・inout 引数は未対応です: {}", orig.clone()))
                        );
                    }
                    if (!re_match(IDENT_RE, &name.clone())) {
                        return Err(self.errf(format!("引数が未対応です: {}", orig.clone())));
                    }
                    return Ok(name.clone());
                }
                _ => {
                    // 💡 Java/C#/C/C++: Type name 形式
                    if (p.clone().contains("...") && (!self.generated)) {
                        return Err(self.errf(format!("可変長引数は未対応です: {}", orig.clone())));
                    }
                    if p.clone().contains("*") {
                        return Err(
                            self.errf(format!("ポインタ引数は未対応です: {}", orig.clone()))
                        );
                    }
                    p = replace_all_str(&p.clone(), "[]", "");
                    let mut fields = fields_str(&p.clone());
                    // 💡 修飾子を取り除く
                    let mut kept: Vec<String> = Vec::new();
                    'lp87: for f in fields.clone().into_iter() {
                        let mut f = f;
                        'sw88: {
                            match f.as_str() {
                                "final" | "const" | "ref" | "out" | "in" | "params"
                                | "unsigned" | "signed" | "long" | "short" => {
                                    if ((f.clone() == "ref") || (f.clone() == "out")) {
                                        return Err(self.errf(format!(
                                            "参照引数は未対応です: {}",
                                            orig.clone()
                                        )));
                                    }
                                    continue 'lp87;
                                }
                                _ => {}
                            }
                        }
                        kept.push(f.clone());
                    }
                    if ((kept.clone().len() as i64) == 0) {
                        return Err(self.errf(format!("引数が未対応です: {}", orig.clone())));
                    }
                    let mut name = kept.clone()[((kept.clone().len() as i64) - 1) as usize].clone();
                    name = trim_prefix(&name.clone(), "&");
                    name = trim_suffix(&name.clone(), "[]");
                    if (!re_match(IDENT_RE, &name.clone())) {
                        return Err(self.errf(format!("引数が未対応です: {}", orig.clone())));
                    }
                    return Ok(name.clone());
                }
            }
        }
        Ok(Default::default())
    }
}

// 💡 topLevelIndex は最上位の文字位置を返す
#[allow(
    unused_mut,
    unused_parens,
    unused_labels,
    unreachable_code,
    unused_assignments
)]
fn top_level_index(s: &str, mut target: u8) -> i64 {
    let mut depth = 0;
    let mut i = 0;
    'lp89: loop {
        if !(i < (s.len() as i64)) {
            break;
        }
        let mut c = byte_at(s, i);
        if ((c == b'"') || (c == b'\'')) {
            i += 1;
            'lp90: while ((i < (s.len() as i64)) && (byte_at(s, i) != c)) {
                if (byte_at(s, i) == b'\\') {
                    i += 1;
                }
                i += 1;
            }
            i += 1;
            continue 'lp89;
        }
        'sw91: {
            match c {
                b'(' | b'[' | b'{' | b'<' => {
                    depth += 1;
                }
                b')' | b']' | b'}' | b'>' => {
                    depth -= 1;
                }
                _ => {
                    if ((c == target) && (depth == 0)) {
                        // 💡 ==, <=, >=, != は対象外
                        if (((target == b'=') && ((i + 1) < (s.len() as i64)))
                            && (byte_at(s, (i + 1)) == b'='))
                        {
                            i += 1;
                            continue 'lp89;
                        }
                        return i;
                    }
                }
            }
        }
        i += 1;
    }
    return (-1);
    Default::default()
}

// 💡 trackVarClass は代入右辺のコンストラクタ呼び出しから変数のクラスを覚える
impl RevCtx {
    #[allow(
        unused_mut,
        unused_parens,
        unused_labels,
        unreachable_code,
        unused_assignments
    )]
    fn track_var_class(&mut self, name: &str, mut rhs: String) {
        rhs = unwrap_outer(trim_space(&rhs.clone()));
        rhs = trim_prefix(&rhs.clone(), "try ");
        let mut m = re_captures("^([A-Z]\\w*)\\s*\\(", &rhs.clone());
        if !m.clone().is_empty() {
            self.var_class
                .insert(name.to_string(), m.clone()[1_usize].clone());
        }
    }
}

// 📌 生成コードの検出と前置部・ラッパーの読み飛ばし
// 💡 detectGenerated は generate 出力のランタイム前置部を検出する
#[allow(
    unused_mut,
    unused_parens,
    unused_labels,
    unreachable_code,
    unused_assignments
)]
fn detect_generated(lang: &str, src: &str) -> bool {
    let mut markers = generated_markers(lang);
    'lp92: for m in markers.clone().into_iter() {
        let mut m = m;
        if (src).contains(&m.clone()) {
            return true;
        }
    }
    return false;
    Default::default()
}

// 💡 blockEnd は start 行の { に対応する閉じ行の番号を返す
#[allow(
    unused_mut,
    unused_parens,
    unused_labels,
    unreachable_code,
    unused_assignments
)]
fn block_end(lines: &[String], mut start: i64) -> i64 {
    let mut depth = 0;
    let mut started = false;
    let mut i = start;
    'lp93: loop {
        if !(i < (lines.len() as i64)) {
            break;
        }
        let mut d = brace_delta(&(lines[(i) as usize].clone()));
        if (d > 0) {
            started = true;
        }
        depth += d;
        if (started && (depth <= 0)) {
            return i;
        }
        i += 1;
    }
    return ((lines.len() as i64) - 1);
    Default::default()
}

// 💡 prescanDispatch は生成コードのメソッドディスパッチ表を読み取る
impl RevCtx {
    #[allow(
        unused_mut,
        unused_parens,
        unused_labels,
        unreachable_code,
        unused_assignments
    )]
    fn prescan_dispatch(&mut self, lines: &[String]) {
        'lp94: for line in lines.iter().cloned() {
            let mut line = line;
            'lp95: for re in vec![DISPATCH_RE, DISPATCH_C_RE].into_iter() {
                let mut re = re;
                let mut m = re_captures(re, &line.clone());
                if !m.clone().is_empty() {
                    let mut key =
                        ((m.clone()[1_usize].clone() + ".") + &(m.clone()[2_usize].clone()));
                    self.dispatch
                        .insert(key.clone(), m.clone()[3_usize].clone());
                    self.dispatch_by_method
                        .entry(m.clone()[2_usize].clone())
                        .or_default()
                        .push(m.clone()[3_usize].clone());
                }
            }
        }
    }
}

// 💡 prescanWrappers は main・ラッパークラス・namespace・Swift外枠do を読み飛ばし対象にする
impl RevCtx {
    #[allow(
        unused_mut,
        unused_parens,
        unused_labels,
        unreachable_code,
        unused_assignments
    )]
    fn prescan_wrappers(&mut self, lines: &[String]) -> std::collections::HashMap<i64, String> {
        let mut rewrite = std::collections::HashMap::new();
        let mut trimmed = vec![String::new(); (lines.len() as i64) as usize];
        'lp96: for (i, l) in lines.iter().cloned().enumerate() {
            let i = i as i64;
            let mut l = l;
            let __t1 = (i) as usize;
            trimmed[__t1] = trim_space(&(strip_line_comment(&l.clone(), vec!["//".to_string()])));
        }
        if (self.lang.clone() == "typescript") {
            // 💡 生成コードの (async () => { ... })(); 外枠を外す
            'lp97: for (i, t) in trimmed.clone().into_iter().enumerate() {
                let i = i as i64;
                let mut t = t;
                if ((t.clone() == "(async () => {") || (t.clone() == "})();")) {
                    self.skip_lines.insert(i, true);
                }
            }
        }
        let mut main_idx = (-1);
        let (mut re, mut ok) = match main_re(&self.lang) {
            Some(v) => (v, true),
            None => ("", false),
        };
        if ok {
            'lp98: for (i, t) in trimmed.clone().into_iter().enumerate() {
                let i = i as i64;
                let mut t = t;
                if (re_match(re, &t.clone()) && t.clone().contains("{")) {
                    main_idx = i;
                    break 'lp98;
                }
            }
        }
        if (main_idx >= 0) {
            let mut end = block_end(lines, main_idx);
            let mut header = trimmed.clone()[(main_idx) as usize].clone();
            let mut rest =
                trim_space(&(slice_from(&header.clone(), (index_str(&header.clone(), "{") + 1))));
            if ((rest.clone() != "") && (rest.clone() != "}")) {
                // 💡 一行 main は中身だけを残す
                rewrite.insert(main_idx, trim_suffix(&rest.clone(), "}"));
                if (end != main_idx) {
                    self.skip_lines.insert(end, true);
                }
            } else {
                self.skip_lines.insert(main_idx, true);
                self.skip_lines.insert(end, true);
                // 💡 main 末尾の return 0; / return; は落とす
                let mut i = (end - 1);
                'lp99: loop {
                    if !(i > main_idx) {
                        break;
                    }
                    if (trimmed.clone()[(i) as usize].clone() == "") {
                        i -= 1;
                        continue 'lp99;
                    }
                    if (((trimmed.clone()[(i) as usize].clone() == "return 0;")
                        || (trimmed.clone()[(i) as usize].clone() == "return;"))
                        || (trimmed.clone()[(i) as usize].clone() == "return 0"))
                    {
                        self.skip_lines.insert(i, true);
                    }
                    break 'lp99;
                    i -= 1;
                }
            }
            // 💡 main を含むクラス（Java/C#）と namespace は外枠として外す
            if (((self.lang.clone() == "java") || (self.lang.clone() == "csharp"))
                || (self.lang.clone() == "cpp"))
            {
                'lp100: for (i, t) in trimmed.clone().into_iter().enumerate() {
                    let i = i as i64;
                    let mut t = t;
                    if (i >= main_idx) {
                        break 'lp100;
                    }
                    let is_wrapper = re_match("^(?:public\\s+|private\\s+|internal\\s+|final\\s+|sealed\\s+|abstract\\s+)*class\\s+(?:Main|Program)\\b", &t)
                        || re_match("^namespace\\s+[\\w.]+\\s*\\{", &t);
                    let is_class = re_match("^(?:public\\s+|private\\s+|internal\\s+|final\\s+|sealed\\s+|abstract\\s+)*class\\s+\\w+", &t);
                    if t.contains('{') {
                        let end = block_end(lines, i);
                        if end > main_idx && is_wrapper {
                            self.skip_lines.insert(i, true);
                            self.skip_lines.insert(end, true);
                        } else if end > main_idx && is_class {
                            // 💡 通常クラス内の main はクラスを閉じて本体を外へ出す
                            match rewrite.get(&main_idx) {
                                Some(prev) if !prev.trim().is_empty() => {
                                    let prev = prev.clone();
                                    rewrite.insert(main_idx, format!("}}\n{}", prev));
                                }
                                _ => {
                                    rewrite.insert(main_idx, "}".to_string());
                                }
                            }
                            self.skip_lines.remove(&main_idx);
                            self.skip_lines.insert(end, true);
                        }
                    }
                }
            }
        }
        if (self.lang.clone() == "swift") {
            // 💡 未捕捉例外を表示する外枠 do-catch を外す
            let mut depth_before = vec![0i64; (lines.len() as i64) as usize];
            let mut d = 0;
            'lp101: for (i, l) in lines.iter().cloned().enumerate() {
                let i = i as i64;
                let mut l = l;
                let __t2 = (i) as usize;
                depth_before[__t2] = d;
                d += brace_delta(&l.clone());
            }
            'lp102: for (i, t) in trimmed.clone().into_iter().enumerate() {
                let i = i as i64;
                let mut t = t;
                if ((t.clone() != "do {") || (depth_before.clone()[(i) as usize] != 0)) {
                    continue 'lp102;
                }
                let mut end = block_end(lines, i);
                let mut uncaught = false;
                let mut x = i;
                'lp103: loop {
                    if !((x <= end) && (x < (lines.len() as i64))) {
                        break;
                    }
                    if (lines[(x) as usize].clone()).contains("未捕捉の例外") {
                        uncaught = true;
                    }
                    x += 1;
                }
                if (!uncaught) {
                    continue 'lp102;
                }
                // 💡 本体は残し、do 行と外枠 catch 以降を落とす
                self.skip_lines.insert(i, true);
                let mut x = (i + 1);
                'lp104: loop {
                    if !((x <= end) && (x < (lines.len() as i64))) {
                        break;
                    }
                    if ((depth_before.clone()[(x) as usize] == 1)
                        && (trimmed.clone()[(x) as usize].clone()).starts_with("} catch"))
                    {
                        let mut y = x;
                        'lp105: loop {
                            if !((y <= end) && (y < (lines.len() as i64))) {
                                break;
                            }
                            self.skip_lines.insert(y, true);
                            y += 1;
                        }
                        break 'lp104;
                    }
                    x += 1;
                }
            }
        }
        return rewrite.clone();
        Default::default()
    }
}

// 💡 prescanGeneratedTry は生成コードの例外機構を try/catch 形へ書き換える
impl RevCtx {
    #[allow(
        unused_mut,
        unused_parens,
        unused_labels,
        unreachable_code,
        unused_assignments
    )]
    fn prescan_generated_try(
        &mut self,
        lines: &[String],
        rewrite: &mut std::collections::HashMap<i64, String>,
    ) {
        let mut trimmed = vec![String::new(); (lines.len() as i64) as usize];
        'lp106: for (i, l) in lines.iter().cloned().enumerate() {
            let i = i as i64;
            let mut l = l;
            let __t1 = (i) as usize;
            trimmed[__t1] = trim_space(&(strip_line_comment(&l.clone(), vec!["//".to_string()])));
        }
        'lp107: for (i, t) in trimmed.clone().into_iter().enumerate() {
            let i = i as i64;
            let mut t = t;
            // 💡 Go: func(){ defer finally; defer recover catch; body }()
            if self.lang == "go" && t == "func() {" {
                let end = block_end(lines, i);
                let mut fin: Option<Vec<String>> = None;
                let mut catch: Option<Vec<String>> = None;
                let mut catch_var = "_e".to_string();
                let mut j = i + 1;
                let mut ok = false;
                while j < end && trimmed[j as usize].starts_with("defer func() {") {
                    let dend = block_end(lines, j);
                    let seg: Vec<String> = lines[(j + 1) as usize..dend as usize].to_vec();
                    if seg.join("\n").contains("recover()") {
                        let mut c: Vec<String> = Vec::new();
                        for l in &seg {
                            let lt = l.trim();
                            let m = re_captures(r"^var\s+(\w+)\s+any\s*=\s*_r", lt);
                            if !m.is_empty() {
                                catch_var = m[1].clone();
                                continue;
                            }
                            if lt.starts_with("if _r :=") || lt == "}" {
                                continue;
                            }
                            c.push(l.clone());
                        }
                        catch = Some(c);
                    } else {
                        fin = Some(seg);
                    }
                    j = dend + 1;
                    ok = true;
                }
                if ok {
                    let body: Vec<String> = lines[j as usize..end as usize].to_vec();
                    let mut out: Vec<String> = vec!["try {".to_string()];
                    out.extend(body);
                    if let Some(catch) = catch.filter(|c| !c.is_empty()) {
                        out.push(format!("}} catch {} {{", catch_var));
                        out.extend(catch);
                    }
                    if let Some(fin) = fin {
                        out.push("} finally {".to_string());
                        out.extend(fin);
                    }
                    out.push("}".to_string());
                    rewrite.insert(i, out.join("\n"));
                    for x in i + 1..=end {
                        self.skip_lines.insert(x, true);
                    }
                    continue 'lp107;
                }
            }
            // 💡 Swift: do { defer { fin } do { body } catch ... }
            if self.lang == "swift"
                && t == "do {"
                && (i as usize) + 1 < lines.len()
                && trimmed[(i + 1) as usize] == "defer {"
            {
                let end = block_end(lines, i);
                let dend = block_end(lines, i + 1);
                let fin: Vec<String> = lines[(i + 2) as usize..dend as usize].to_vec();
                let inner = dend + 1;
                if inner < end && trimmed[inner as usize] == "do {" {
                    let iend = block_end(lines, inner);
                    let mut body: Vec<String> = Vec::new();
                    let mut catch: Option<Vec<String>> = None;
                    let mut catch_var = "_e".to_string();
                    let mut mode = "body";
                    for x in inner + 1..iend {
                        let lt = trimmed[x as usize].clone();
                        if lt.contains("catch let _ex as UniThrow") {
                            mode = "catch";
                            if catch.is_none() {
                                catch = Some(Vec::new());
                            }
                            continue;
                        }
                        if lt == "} catch {" {
                            mode = "skip";
                            continue;
                        }
                        let m = re_captures(r"^var\s+(\w+)\s*:\s*V\s*=\s*_ex\.value", &lt);
                        if !m.is_empty() {
                            catch_var = m[1].clone();
                            continue;
                        }
                        if lt.starts_with("var ") && lt.contains("\\(error)") {
                            continue;
                        }
                        match mode {
                            "body" => body.push(lines[x as usize].clone()),
                            "catch" => {
                                if let Some(c) = catch.as_mut() {
                                    c.push(lines[x as usize].clone());
                                }
                            }
                            _ => {}
                        }
                    }
                    let mut out: Vec<String> = vec!["try {".to_string()];
                    out.extend(body);
                    if let Some(catch) = catch.filter(|c| !c.is_empty()) {
                        out.push(format!("}} catch {} {{", catch_var));
                        out.extend(catch);
                    }
                    out.push("} finally {".to_string());
                    out.extend(fin);
                    out.push("}".to_string());
                    rewrite.insert(i, out.join("\n"));
                    for x in i + 1..=end {
                        self.skip_lines.insert(x, true);
                    }
                    continue 'lp107;
                }
            }
            // 💡 Rust/C/C++: try/catch 直後の { ... } ブロックは finally
            if matches!(self.lang.as_str(), "rust" | "c" | "cpp") && t == "{" && i > 0 {
                let mut prev = String::new();
                for x in (0..i).rev() {
                    if !trimmed[x as usize].is_empty() {
                        prev = trimmed[x as usize].clone();
                        break;
                    }
                }
                if prev == "}" && self.generated {
                    // 💡 生成コードでは finally ブロックとして扱う（手書きの裸ブロックも同様）
                    rewrite.insert(i, "finally {".to_string());
                    continue 'lp107;
                }
            }
            // 💡 Rust: catch_unwind 形式
            if ((self.lang.clone() == "rust") && t.clone().contains("catch_unwind")) {
                rewrite.insert(i, "try {".to_string());
                let end = block_end(lines, i);
                let mut catch_var = "_e".to_string();
                // 💡 外側の深さだけを見て、入れ子 try の catch 変数で上書きしない
                let mut depth_before: std::collections::HashMap<i64, i64> =
                    std::collections::HashMap::new();
                let mut depth = 0i64;
                for j in i..=end {
                    if j >= lines.len() as i64 {
                        break;
                    }
                    depth_before.insert(j, depth);
                    depth += brace_delta(&lines[j as usize]);
                }
                for j in i + 1..=end {
                    if j >= lines.len() as i64 {
                        break;
                    }
                    if depth_before.get(&j).copied().unwrap_or(0) == 1
                        && trimmed[j as usize].starts_with("Err(_ex) =>")
                    {
                        let k = j + 1;
                        if k <= end && k < lines.len() as i64 {
                            let m = re_captures(r"let\s+mut\s+(\w+)\s*:", &trimmed[k as usize]);
                            if !m.is_empty() && trimmed[k as usize].contains("_ex") {
                                catch_var = m[1].clone();
                                self.skip_lines.insert(k, true);
                            }
                        }
                        break;
                    }
                }
                for j in i + 1..=end {
                    if j >= lines.len() as i64 {
                        break;
                    }
                    if depth_before.get(&j).copied().unwrap_or(0) != 1 {
                        continue;
                    }
                    if trimmed[j as usize].starts_with("}))") {
                        rewrite.insert(j, format!("}} catch {} {{", catch_var));
                    }
                    if trimmed[j as usize].starts_with("Ok(_) =>")
                        || trimmed[j as usize].starts_with("Err(_ex) =>")
                    {
                        self.skip_lines.insert(j, true);
                    }
                }
                // 💡 Err ブロックの閉じが catch の閉じになり、match の閉じは落とす
                self.skip_lines.insert(end, true);
                continue 'lp107;
            }
            // 💡 C: setjmp 形式
            if ((self.lang.clone() == "c") && t.clone().starts_with("uniJmpTop++")) {
                self.skip_lines.insert(i, true);
                continue 'lp107;
            }
            if ((self.lang.clone() == "c") && t.clone().contains("setjmp(")) {
                rewrite.insert(i, "try {".to_string());
                continue 'lp107;
            }
            if ((self.lang.clone() == "c") && t.clone().starts_with("uniJmpTop--")) {
                self.skip_lines.insert(i, true);
                continue 'lp107;
            }
            if ((self.lang.clone() == "c") && (t.clone() == "} else {")) {
                // 💡 直後が V e = uniThrown; なら catch へ変換する
                let mut n = next_meaningful(&trimmed, i);
                if (n >= 0) {
                    let mut m = re_captures(
                        "^V\\s+(\\w+)\\s*=\\s*uniThrown;",
                        &(trimmed.clone()[(n) as usize].clone()),
                    );
                    if !m.clone().is_empty() {
                        rewrite.insert(
                            i,
                            (("} catch ".to_string() + &(m.clone()[1_usize].clone())) + " {"),
                        );
                        self.skip_lines.insert(n, true);
                        continue 'lp107;
                    }
                }
            }
            // 💡 Swift: do / catch let _ex as UniThrow 形式
            if (((self.lang.clone() == "swift") && t.clone().contains("catch let _ex as UniThrow"))
                && (!self.skip_lines.get(&(i)).copied().unwrap_or(false)))
            {
                let mut catch_var = "_e".to_string();
                let mut n = next_meaningful(&trimmed, i);
                if (n >= 0) {
                    let mut m = re_captures(
                        "^var\\s+(\\w+)\\s*:\\s*V\\s*=\\s*_ex\\.value",
                        &(trimmed.clone()[(n) as usize].clone()),
                    );
                    if !m.clone().is_empty() {
                        catch_var = m.clone()[1_usize].clone();
                        self.skip_lines.insert(n, true);
                    }
                }
                if t.clone().starts_with("}") {
                    rewrite.insert(i, (("} catch ".to_string() + &catch_var.clone()) + " {"));
                } else {
                    rewrite.insert(i, (("catch ".to_string() + &catch_var.clone()) + " {"));
                }
                // 💡 続く汎用 catch ブロックは重複するため落とす
                let mut depth = 1;
                let mut j = (i + 1);
                'lp110: loop {
                    if !(j < (lines.len() as i64)) {
                        break;
                    }
                    if ((depth == 1) && (trimmed.clone()[(j) as usize].clone() == "} catch {")) {
                        // 💡 汎用 catch の開始から閉じの直前まで落とし、閉じは残す
                        let mut d2 = 1;
                        let mut end = j;
                        let mut k = (j + 1);
                        'lp111: loop {
                            if !(k < (lines.len() as i64)) {
                                break;
                            }
                            d2 += brace_delta(&(lines[(k) as usize].clone()));
                            if (d2 <= 0) {
                                end = k;
                                break 'lp111;
                            }
                            k += 1;
                        }
                        let mut x = j;
                        'lp112: loop {
                            if !(x < end) {
                                break;
                            }
                            self.skip_lines.insert(x, true);
                            x += 1;
                        }
                        rewrite.insert(end, "}".to_string());
                        break 'lp110;
                    }
                    depth += brace_delta(&(lines[(j) as usize].clone()));
                    if (depth <= 0) {
                        break 'lp110;
                    }
                    j += 1;
                }
                continue 'lp107;
            }
            // 💡 Java/C#/Kotlin/C++/PHP: catch (... _ex) + 次行のメッセージ取り出し
            if (t.clone().contains("catch") && t.clone().contains("_ex")) {
                let mut n = next_meaningful(&trimmed, i);
                if (n >= 0) {
                    let mut patterns: Vec<String> = vec!["^(?:Object|object|var|V|String|string)\\s+(\\w+)\\s*=\\s*_ex\\d*\\.(?:getMessage\\(\\)|Message|message);?$".to_string(), "^var\\s+(\\w+)\\s*:\\s*Any\\?\\s*=\\s*_ex\\d*\\.message;?$".to_string(), "^V\\s+(\\w+)\\s*=\\s*_ex\\d*;?$".to_string(), "^\\$(\\w+)\\s*=\\s*\\$_ex->getMessage\\(\\);?$".to_string()];
                    'lp113: for re in patterns.clone().into_iter() {
                        let mut re = re;
                        let mut m =
                            re_captures(&re.clone(), &(trimmed.clone()[(n) as usize].clone()));
                        if !m.clone().is_empty() {
                            if t.clone().starts_with("}") {
                                rewrite.insert(
                                    i,
                                    (("} catch ".to_string() + &(m.clone()[1_usize].clone()))
                                        + " {"),
                                );
                            } else {
                                rewrite.insert(
                                    i,
                                    (("catch ".to_string() + &(m.clone()[1_usize].clone())) + " {"),
                                );
                            }
                            self.skip_lines.insert(n, true);
                            break 'lp113;
                        }
                    }
                }
            }
        }
    }
}

// 💡 prescanGeneratedFor は生成コードの反復形式（_item 経由・C の裸ブロック）を吸収する
impl RevCtx {
    #[allow(
        unused_mut,
        unused_parens,
        unused_labels,
        unreachable_code,
        unused_assignments
    )]
    fn prescan_generated_for(
        &mut self,
        lines: &[String],
        rewrite: &mut std::collections::HashMap<i64, String>,
    ) {
        let mut trimmed = vec![String::new(); (lines.len() as i64) as usize];
        'lp114: for (i, l) in lines.iter().cloned().enumerate() {
            let i = i as i64;
            let mut l = l;
            let __t1 = (i) as usize;
            trimmed[__t1] = trim_space(&(strip_line_comment(&l.clone(), vec!["//".to_string()])));
        }
        'lp115: for (i, t) in trimmed.clone().into_iter().enumerate() {
            let i = i as i64;
            let mut t = t;
            // 💡 Kotlin/Swift/C++: for (_itemN in ...) { var x = _itemN
            let mut m = re_captures("_item(\\d+)", &t.clone());
            if (!m.clone().is_empty() && t.clone().starts_with("for")) {
                let mut n = next_meaningful(&trimmed, i);
                if (n >= 0) {
                    let mut decl_re = (("^(?:var|let|val|V|auto|Object|object)\\s+(\\w+)(?:\\s*:[^=]+)?\\s*=\\s*_item".to_string() + &(m.clone()[1_usize].clone())) + ";?$");
                    let mut dm = re_captures(&decl_re, &(trimmed.clone()[(n) as usize].clone()));
                    if !dm.clone().is_empty() {
                        rewrite.insert(
                            i,
                            replace_n_str(
                                &t.clone(),
                                &("_item".to_string() + &(m.clone()[1_usize].clone())),
                                &(dm.clone()[1_usize].clone()),
                                1,
                            ),
                        );
                        self.skip_lines.insert(n, true);
                        continue 'lp115;
                    }
                }
            }
            // 💡 C: { V _iterN = xs; for (int _iN = 0; ... uniListLen(_iterN) ...) { V x = uniIndexNum(_iterN, _iN);
            if (self.lang.clone() == "c") {
                let mut m = re_captures("^\\{\\s*V\\s+(_iter\\d+)\\s*=\\s*(.+);$", &t.clone());
                if !m.clone().is_empty() {
                    let mut n1 = next_meaningful(&trimmed, i);
                    if ((n1 < 0)
                        || (!(trimmed.clone()[(n1) as usize].clone()).contains(
                            &(("uniListLen(".to_string() + &(m.clone()[1_usize].clone())) + ")"),
                        )))
                    {
                        continue 'lp115;
                    }
                    let mut n2 = next_meaningful(&trimmed, n1);
                    if (n2 < 0) {
                        continue 'lp115;
                    }
                    let mut dm = re_captures(
                        &(("^V\\s+(\\w+)\\s*=\\s*uniIndexNum\\(".to_string()
                            + &(m.clone()[1_usize].clone()))
                            + ","),
                        &(trimmed.clone()[(n2) as usize].clone()),
                    );
                    if dm.clone().is_empty() {
                        continue 'lp115;
                    }
                    rewrite.insert(
                        i,
                        (((("for (".to_string() + &(dm.clone()[1_usize].clone())) + " in ")
                            + &(trim_space(&(m.clone()[2_usize].clone()))))
                            + ") {"),
                    );
                    self.skip_lines.insert(n1, true);
                    self.skip_lines.insert(n2, true);
                    // 💡 裸ブロックの閉じ括弧を落とす（for の閉じは残す）
                    let mut end = block_end(lines, i);
                    self.skip_lines.insert(end, true);
                }
            }
        }
    }
}

// 📌 波括弧言語の変換本体
// 💡 braceToUni は TypeScript/PHP/Rust/Java/C#/Kotlin/Swift/C/C++ の部分集合を変換する
// 💡 brace_preprocess は async 外枠・静的フィールド形式を通常形へ寄せる
impl RevCtx {
    fn prescan_static_inits(&mut self, lines: &[String]) {
        let mut decl_null: HashMap<String, bool> = HashMap::new();
        let mut class_field_null: HashMap<String, bool> = HashMap::new();
        let literal = r#"^(-?\d+(?:\.\d+)?|"(?:[^"\\]|\\.)*"|'(?:[^'\\]|\\.)*'|true|false|null|nil|None|\[.*\]|\{.*\}|V::Num\(-?[\d.]+\)|vnum\(-?[\d.]+\))$"#;
        let mut depth = 0i64;
        let mut cur_class = String::new();
        let mut class_depth = -1i64;
        for (i, raw) in lines.iter().enumerate() {
            let t = strip_line_comment(raw, vec!["//".to_string()])
                .trim()
                .to_string();
            if t.is_empty() {
                continue;
            }
            let m = re_captures(
                r"^(?:public\s+|private\s+|internal\s+|final\s+|open\s+|abstract\s+|sealed\s+|data\s+)*(?:class|struct|interface|trait)\s+(\w+)",
                &t,
            );
            if !m.is_empty() && t.contains('{') {
                cur_class = m[1].clone();
                class_depth = depth;
            }
            let m1 = re_captures(r"^thread_local!\s*\{\s*static\s+UNI_STATIC_(\w+)\s*:", &t);
            let m2 = re_captures(
                r"^(?:var|let|val)\s+(\w+)(?:\s*:\s*[^=]+)?(?:\s*=\s*(null|nil|None))?;?$",
                &t,
            );
            let m3 = if self.lang == "typescript" {
                re_captures(
                    r"^(?:public\s+|private\s+|protected\s+|readonly\s+)*static\s+(\w+)[?!]?(?:\s*:\s*[^=]+)?(?:\s*=\s*(null|nil|undefined))?;?$",
                    &t,
                )
            } else {
                Vec::new()
            };
            let m4 = re_captures(
                r"^(?:public\s+|private\s+|protected\s+|internal\s+)*(?:static\s+)(?:[\w:<>\[\], ?*&]+\s+)?\$?(\w+)\s*(?:=\s*(null|nil))?;?$",
                &t,
            );
            let m5 = re_captures(r"^V\s+(\w+)\s*;$", &t);
            let m6 = re_captures(
                r"^(?:public\s+|private\s+|protected\s+|internal\s+|final\s+|const\s+)*[\w:]+(?:<[^>]*>)?(?:\[\])?\s+(\w+)\s*(?:=\s*(null|nil))?;?$",
                &t,
            );
            if !m1.is_empty() {
                decl_null.insert(m1[1].clone(), true);
            } else if !m2.is_empty() {
                if !t.contains('=') || (m2.len() > 2 && !m2[2].is_empty()) {
                    decl_null.insert(m2[1].clone(), true);
                }
            } else if !m3.is_empty() {
                let name = m3[1].clone();
                if !cur_class.is_empty() {
                    class_field_null.insert(format!("{}.{}", cur_class, name), true);
                    decl_null.insert(format!("{}_{}", cur_class, name), true);
                }
                decl_null.insert(name, true);
            } else if !m4.is_empty() && !t.contains('(') {
                let name = m4[1].clone();
                if !cur_class.is_empty() {
                    class_field_null.insert(format!("{}.{}", cur_class, name), true);
                    decl_null.insert(format!("{}_{}", cur_class, name), true);
                    if self.lang == "php" {
                        self.static_fields.insert(
                            format!("{}_{}", cur_class, name),
                            format!("{}.{}", cur_class, name),
                        );
                    }
                }
                decl_null.insert(name, true);
            } else if !m5.is_empty() {
                decl_null.insert(m5[1].clone(), true);
            } else if !m6.is_empty()
                && !t.contains('(')
                && (!t.contains('=') || (m6.len() > 2 && !m6[2].is_empty()))
            {
                decl_null.insert(m6[1].clone(), true);
            }
            if depth <= 1 {
                let ma = re_captures(r"^([A-Z]\w*)\.(\w+)\s*=\s*(.+?);?$", &t);
                if !ma.is_empty() {
                    let key = format!("{}.{}", ma[1], ma[2]);
                    if class_field_null.get(&key).copied().unwrap_or(false)
                        && !self.static_inits.contains_key(&key)
                        && re_match(literal, ma[3].trim())
                    {
                        self.static_inits.insert(key, ma[3].trim().to_string());
                        self.static_init_skip.insert(i as i64, true);
                    }
                } else {
                    let mb = re_captures(r"^(\w+)\s*=\s*(.+?);?$", &t);
                    if !mb.is_empty()
                        && decl_null.get(&mb[1]).copied().unwrap_or(false)
                        && !self.static_inits.contains_key(&mb[1])
                        && re_match(literal, mb[2].trim())
                    {
                        self.static_inits
                            .insert(mb[1].clone(), mb[2].trim().to_string());
                        self.static_init_skip.insert(i as i64, true);
                    }
                }
            }
            depth += brace_delta(&t);
            if !cur_class.is_empty() && depth <= class_depth {
                cur_class = String::new();
                class_depth = -1;
            }
        }
    }
    fn is_import_line(&self, content: &str) -> bool {
        re_match(r"^(import|using|use|package)\s+", content)
    }
    fn check_import_line(&self, content: &str) -> Result<(), String> {
        if !self.is_import_line(content) {
            return Ok(());
        }
        match self.lang.as_str() {
            "typescript" => {
                if content.starts_with("import type ") {
                    return Ok(());
                }
                Err(self.errf(format!(
                    "{} は未対応です（UniLangにモジュール機構がありません）",
                    content
                )))
            }
            "php" => Err(self.errf(format!(
                "{} は未対応です（UniLangにモジュール機構がありません）",
                content
            ))),
            "rust" => Err(self.errf(format!(
                "{} は未対応です（UniLangにモジュール機構がなく、対応する組み込みもありません）",
                content
            ))),
            "kotlin" => {
                let m = re_captures(r"^import\s+[\w.]+\.(\w+)$", content);
                if !m.is_empty() {
                    let rest = self.src.replacen(content, "", 1);
                    if re_match(&format!(r"\b{}\b", regex::escape(&m[1])), &rest) {
                        return Err(self.errf(format!("{} は未対応です（UniLangにモジュール機構がなく、{} に対応する組み込みもありません）",content,m[1])));
                    }
                }
                if content.ends_with(".*") {
                    return Err(self.errf(format!(
                        "{} は未対応です（UniLangにモジュール機構がありません）",
                        content
                    )));
                }
                Ok(())
            }
            _ => Ok(()),
        }
    }
}
fn brace_preprocess(lang: &str, src: &str) -> String {
    let mut src = src.to_string();
    if lang == "php" {
        src = re_replace_all(r"([A-Z]\w*)::\$(\w+)", &src, "${1}_$2");
        let lines: Vec<String> = src.split('\n').map(|x| x.to_string()).collect();
        let mut out: Vec<String> = Vec::new();
        let mut i = 0usize;
        while i < lines.len() {
            if i + 1 < lines.len()
                && lines[i].contains("function ")
                && lines[i + 1]
                    .trim()
                    .starts_with("return new UniTask(function() use (")
            {
                out.push(format!("async {}", lines[i].trim()));
                i += 1;
                while i + 1 < lines.len() && lines[i + 1].trim() != "});" {
                    i += 1;
                    out.push(lines[i].clone());
                }
                i += 2;
                continue;
            }
            out.push(lines[i].clone());
            i += 1;
        }
        src = out.join("\n");
    }
    if lang == "rust" {
        let mut lines: Vec<String> = src.split('\n').map(|x| x.to_string()).collect();
        for line in lines.iter_mut() {
            let m = re_captures(
                r"^(\s*)\{ let _uni_v = (.+); UNI_STATIC_(\w+)\.with\(\|c\| \*c\.borrow_mut\(\) = _uni_v\); \}$",
                line,
            );
            if !m.is_empty() {
                *line = format!("{}{} = {};", m[1], m[3], m[2]);
            }
        }
        src = lines.join("\n");
        let lines: Vec<String> = src.split('\n').map(|x| x.to_string()).collect();
        let mut out: Vec<String> = Vec::new();
        let mut i = 0usize;
        while i < lines.len() {
            let t = lines[i].trim().to_string();
            let m = re_captures(r"^fn\s+(\w+)__uni_impl\((.*)\)\s*->\s*V\s*\{$", &t);
            if !m.is_empty() {
                let params = m[2].replace("__uni_arg", "");
                out.push(format!("async fn {}({}) -> V {{", m[1], params));
                i += 1;
                continue;
            }
            let m = re_captures(r"^fn\s+(\w+)\((.*)\)\s*->\s*V\s*\{$", &t);
            if !m.is_empty()
                && i + 2 < lines.len()
                && lines[i + 1].contains(&format!(
                    "uni_make_task(Box::new(move || {}__uni_impl(",
                    m[1]
                ))
            {
                i += 3;
                continue;
            }
            let m = re_captures(r"^let mut (\w+): V = (\w+)__uni_arg;$", &t);
            if !m.is_empty() && m[1] == m[2] {
                i += 1;
                continue;
            }
            out.push(lines[i].clone());
            i += 1;
        }
        src = out.join("\n");
        src = re_replace_all(
            r"UNI_STATIC_(\w+)\.with\(\|c\| c\.borrow\(\)(?:\.clone\(\))?\)",
            &src,
            "$1",
        );
    }
    if lang == "csharp" {
        src = replace_outside(&src, r"@(\w+)", "$1");
    }
    if matches!(lang, "java" | "csharp" | "kotlin" | "swift" | "c" | "cpp") {
        let lines: Vec<String> = src.split('\n').map(|x| x.to_string()).collect();
        let mut out: Vec<String> = Vec::new();
        let mut i = 0usize;
        while i < lines.len() {
            let t = lines[i].trim().to_string();
            if t.contains("__uni_thunk(") {
                if t.ends_with(';') {
                    i += 1;
                    continue;
                }
                if t.ends_with('{') {
                    let mut depth = 1i64;
                    while i + 1 < lines.len() && depth > 0 {
                        i += 1;
                        depth += brace_delta(&lines[i]);
                    }
                    i += 1;
                    continue;
                }
            }
            if i + 1 < lines.len()
                && (lines[i + 1].contains("return new UniTask(")
                    || lines[i + 1].contains("return UniTask {")
                    || lines[i + 1].contains("return uniMakeTask("))
                && t.contains('(')
                && t.ends_with('{')
            {
                let mut depth = 1i64;
                i += 1;
                while i + 1 < lines.len() && depth > 0 {
                    i += 1;
                    depth += brace_delta(&lines[i]);
                }
                i += 1;
                continue;
            }
            if lang == "c"
                && i + 2 < lines.len()
                && lines[i + 2].contains("return uniMakeTask(")
                && t.ends_with('{')
            {
                let mut depth = 1i64;
                i += 1;
                while i + 1 < lines.len() && depth > 0 {
                    i += 1;
                    depth += brace_delta(&lines[i]);
                }
                i += 1;
                continue;
            }
            if t.contains("__uni_impl(") && t.ends_with(';') {
                i += 1;
                continue;
            }
            if t.contains("__uni_impl(") && t.ends_with('{') {
                let mut h = t.replacen("__uni_impl", "", 1).replace("__uni_arg", "");
                match lang {
                    "java" | "csharp" => h = h.replacen("static ", "static async ", 1),
                    "kotlin" => h = format!("suspend {}", h),
                    "swift" => h = h.replacen(") throws", ") async throws", 1),
                    "c" | "cpp" => h = format!("async {}", h),
                    _ => {}
                }
                out.push(h);
                i += 1;
                continue;
            }
            let m = re_captures(r"^(?:var|let) (\w+)(?:: [^=]+)? = (\w+)__uni_arg$", &t);
            if !m.is_empty() && m[1] == m[2] {
                i += 1;
                continue;
            }
            out.push(lines[i].clone());
            i += 1;
        }
        src = out.join("\n");
    }
    src
}

#[allow(
    unused_mut,
    unused_parens,
    unused_labels,
    unreachable_code,
    unused_assignments
)]
fn brace_to_uni(lang: &str, src: &str) -> Result<String, String> {
    let src_owned = brace_preprocess(lang, src);
    let src = src_owned.as_str();
    let mut c = new_rev_ctx(lang, src);
    let mut lines = rev_lines(src.to_string(), false);
    c.prescan_dispatch(&lines.clone());
    c.prescan_static_inits(&lines.clone());
    let mut rewrite = c.prescan_wrappers(&lines.clone());
    c.prescan_generated_try(&lines.clone(), &mut rewrite);
    c.prescan_generated_for(&lines.clone(), &mut rewrite);
    'lp116: for (i, raw) in lines.clone().into_iter().enumerate() {
        let i = i as i64;
        let mut raw = raw;
        c.line_no = (i + 1);
        if c.static_init_skip.get(&(i)).copied().unwrap_or(false) {
            continue 'lp116;
        }
        if c.skip_lines.get(&(i)).copied().unwrap_or(false) {
            if c.skip_depth >= 0 {
                c.depth += brace_delta(&raw);
                if c.depth <= c.skip_depth {
                    c.skip_depth = -1;
                }
            }
            continue 'lp116;
        }
        let mut content = raw.clone();
        let (mut r, mut ok) = match rewrite.get(&(i)) {
            Some(v) => (v.clone(), true),
            None => (String::new(), false),
        };
        if ok {
            content = r.clone();
        }
        let mut markers = vec!["//".to_string()];
        if (lang == "php") {
            markers.push("#".to_string());
        }
        content = trim_space(&(strip_line_comment(&content.clone(), markers.clone().clone())));
        if (content.clone() == "") {
            continue 'lp116;
        }
        if content.contains('\n') {
            for part in content.clone().split('\n') {
                let part = part.trim();
                if part.is_empty() {
                    continue;
                }
                c.process_line(part.to_string())?;
            }
            continue 'lp116;
        }
        if (c.skip_depth >= 0) {
            c.depth += brace_delta(&content.clone());
            if (c.depth <= c.skip_depth) {
                c.skip_depth = (-1);
            }
            continue 'lp116;
        }
        {
            let m = re_captures(
                r"^thread_local!\s*\{\s*static\s+UNI_STATIC_(\w+)\s*:",
                &content,
            );
            if !m.is_empty() {
                let mut init = c.static_inits.get(&m[1]).cloned().unwrap_or_default();
                if init.is_empty() {
                    init = "null".to_string();
                } else {
                    init = c.expr(init)?;
                }
                c.declared.insert(m[1].clone(), true);
                c.emit(&format!("let {} = {}", m[1], init));
                continue 'lp116;
            }
        }
        if c.is_prelude_line(&content) {
            if brace_delta(&content) > 0 {
                c.skip_depth = c.depth;
                c.depth += brace_delta(&content);
                if c.depth <= c.skip_depth {
                    c.skip_depth = -1;
                }
            }
            continue 'lp116;
        }
        // 💡 一行に複数文がある場合は最上位の ; で分ける
        let mut parts = split_top(&content.clone(), b';');
        if ((parts.clone().len() as i64) > 1) {
            let mut non_empty = 0;
            'lp117: for p in parts.clone().into_iter() {
                let mut p = p;
                if (!trim_space(&p.clone()).is_empty()) {
                    non_empty += 1;
                }
            }
            if ((non_empty > 1) && (!content.clone().starts_with("for"))) {
                'lp118: for p in parts.clone().into_iter() {
                    let mut p = p;
                    p = trim_space(&p.clone());
                    if (p.clone() == "") {
                        continue 'lp118;
                    }
                    let mut err = split_unit(c.process_line(p.clone()));
                    if err.clone().is_some() {
                        return err.clone().map_or(Ok("".to_string()), Err);
                    }
                }
                continue 'lp116;
            }
        }
        let mut err = split_unit(c.process_line(content.clone()));
        if err.clone().is_some() {
            return err.clone().map_or(Ok("".to_string()), Err);
        }
    }
    if (c.depth != 0) {
        return Err(format!(
            "{}逆変換: ブロックが閉じていません（深さ {}）",
            lang, c.depth
        ));
    }
    return Ok((c.out).join("\n") + "\n");
    Ok(Default::default())
}

// 💡 inClassDirect はクラス直下にいるか調べる
impl RevCtx {
    #[allow(
        unused_mut,
        unused_parens,
        unused_labels,
        unreachable_code,
        unused_assignments
    )]
    fn in_class_direct(&mut self) -> bool {
        return (((self.class_stack.len() as i64) > 0)
            && (self.depth
                == (self.class_stack[((self.class_stack.len() as i64) - 1) as usize]
                    .clone()
                    .depth_before
                    + 1)));
        Default::default()
    }
}

// 💡 openBlock はブロック開始行を出す
impl RevCtx {
    #[allow(
        unused_mut,
        unused_parens,
        unused_labels,
        unreachable_code,
        unused_assignments
    )]
    fn open_block(&mut self, mut line: String, mut loop_inc: Option<String>) {
        self.emit(&line.clone());
        if loop_inc.is_some() {
            self.loops.push(RevLoop {
                depth_before: self.depth,
                inc: loop_inc.clone().unwrap(),
            });
        }
        self.depth += 1;
    }
}

// 💡 closeBlock はブロック終了行を出す（古典的 for の増分を前に挿入）
impl RevCtx {
    #[allow(
        unused_mut,
        unused_parens,
        unused_labels,
        unreachable_code,
        unused_assignments
    )]
    fn close_block(&mut self) {
        if (((self.loops.len() as i64) > 0)
            && (self.loops[((self.loops.len() as i64) - 1) as usize]
                .clone()
                .depth_before
                == (self.depth - 1)))
        {
            let mut loop_ = self.loops[((self.loops.len() as i64) - 1) as usize].clone();
            self.loops.truncate(self.loops.len() - 1);
            if (loop_.clone().inc.clone() != "") {
                self.emit(&(loop_.clone().inc.clone()));
            }
        }
        if (((self.class_stack.len() as i64) > 0)
            && (self.class_stack[((self.class_stack.len() as i64) - 1) as usize]
                .clone()
                .depth_before
                == (self.depth - 1)))
        {
            self.class_stack.truncate(self.class_stack.len() - 1);
        }
        if (((self.fn_scopes.len() as i64) > 0)
            && (self.fn_scopes[((self.fn_scopes.len() as i64) - 1) as usize]
                .clone()
                .depth_before
                == (self.depth - 1)))
        {
            self.fn_scopes.truncate(self.fn_scopes.len() - 1);
            self.cur_fn = String::new();
        }
        self.depth -= 1;
        self.emit("}");
    }
}

// 💡 processRest は { の後ろに続く同一行の文を処理してブロックを閉じる
impl RevCtx {
    #[allow(
        unused_mut,
        unused_parens,
        unused_labels,
        unreachable_code,
        unused_assignments
    )]
    fn process_rest(&mut self, mut rest: String) -> Result<(), String> {
        rest = trim_space(&rest.clone());
        if (rest.clone() == "") {
            return Ok(());
        }
        if (rest.clone() == "}") {
            self.close_block();
            return Ok(());
        }
        let mut close_after = rest.clone().ends_with("}");
        if close_after {
            rest = trim_space(&(slice_to(&rest.clone(), ((rest.clone().len() as i64) - 1))));
        }
        // 💡 try { A } catch e { B } のような一行形式を分ける
        'lp119: for sep in vec!["} catch".to_string(), "} else".to_string()].into_iter() {
            let mut sep = sep;
            let mut idx = index_str(&rest.clone(), &sep.clone());
            if ((idx >= 0) && (!inside_string(&rest.clone(), idx))) {
                let mut left = trim_space(&(slice_to(&rest.clone(), idx)));
                let mut right = trim_space(&(slice_from(&rest.clone(), idx)));
                if (left.clone() != "") {
                    'lp120: for part in split_top(&left.clone(), b';').into_iter() {
                        let mut part = part;
                        part = trim_space(&part.clone());
                        if (part.clone() == "") {
                            continue 'lp120;
                        }
                        let mut err = split_unit(self.process_line(part.clone()));
                        if err.clone().is_some() {
                            return err.clone().map_or(Ok(()), Err);
                        }
                    }
                }
                let mut err = split_unit(self.process_line(right.clone()));
                if err.clone().is_some() {
                    return err.clone().map_or(Ok(()), Err);
                }
                if close_after {
                    self.close_block();
                }
                return Ok(());
            }
        }
        'lp121: for p in split_top(&rest.clone(), b';').into_iter() {
            let mut p = p;
            p = trim_space(&p.clone());
            if (p.clone() == "") {
                continue 'lp121;
            }
            let mut err = split_unit(self.process_line(p.clone()));
            if err.clone().is_some() {
                return err.clone().map_or(Ok(()), Err);
            }
        }
        if close_after {
            self.close_block();
        }
        return Ok(());
        Ok(())
    }
}

// 💡 isPreludeLine は生成コードの前置部（ヘルパー定義等）か調べる
impl RevCtx {
    #[allow(
        unused_mut,
        unused_parens,
        unused_labels,
        unreachable_code,
        unused_assignments
    )]
    fn is_prelude_line(&mut self, content: &str) -> bool {
        if (!self.generated) {
            return false;
        }
        if (content).contains("std::panic::set_hook") {
            return true;
        }
        if re_match("^(typedef|typealias|struct UniThrow|final class Uni(List|Dict)|enum V\\b|static jmp_buf|static int uniJmpTop|static V uniThrown)", content) {
            return true;
        }
        if ((self.lang.clone() == "c") || (self.lang.clone() == "cpp")) {
            // 💡 struct V / typedef struct Impl 等の型定義ブロック
            if re_match("^(typedef\\s+)?struct\\s+\\w*\\s*\\{?$", content) {
                return true;
            }
            if ((content == "} Impl;") || (content == "struct V { Impl* p; };")) {
                return true;
            }
            // 💡 プロトタイプ宣言
            if re_match("^(?:static\\s+)?V\\s+\\w+\\s*\\(.*\\);$", content) {
                return true;
            }
            if re_match(
                "^static\\s+(?:char\\*|double|bool|int|void|V)\\s+\\w+\\s*\\(",
                content,
            ) {
                // 💡 ヘルパー名で判定する
            }
        }
        if content.starts_with("struct UniTaskState")
            || content.starts_with("static class UniTask")
            || content.starts_with("final class UniTask")
            || content.starts_with("typedef V (*UniTaskRun)")
            || content.starts_with("typedef struct UniTaskState")
            || content.starts_with("static UniTaskState** uniTasks")
            || content.starts_with("static int uniTaskCount")
            || content.starts_with("static int uniTaskCap")
        {
            return true;
        }
        if content.starts_with("thread_local!")
            || content.starts_with("typealias ")
            || content.starts_with("struct UniThrow")
            || content.starts_with("final class UniList")
            || content.starts_with("final class UniDict")
            || content.starts_with("class UniTask")
            || content.starts_with("import Foundation")
        {
            return true;
        }
        let mut name = "".to_string();
        let mut patterns: Vec<String> = vec![
            "^(?:pub\\s+)?fn\\s+(\\w+)".to_string(),
            "^function\\s+(\\w+)".to_string(),
            "^fun\\s+(\\w+)".to_string(),
            "^func\\s+(\\w+)".to_string(),
            "^(?:public\\s+|private\\s+)?static\\s+[\\w:<>\\[\\], ?*&]+\\s+(\\w+)\\s*\\("
                .to_string(),
            "^(?:static\\s+)?(?:V|void|char\\*|double|bool|int)\\s+(\\w+)\\s*\\(".to_string(),
        ];
        'lp122: for re in patterns.clone().into_iter() {
            let mut re = re;
            let mut m = re_captures(&re.clone(), content);
            if !m.clone().is_empty() {
                name = m.clone()[1_usize].clone();
                break 'lp122;
            }
        }
        if matches!(
            name.as_str(),
            "uniCallValue"
                | "uniCallMember"
                | "uniDisplayValue"
                | "uniLenValue"
                | "uniCallValueTyped"
                | "uniSubstType"
        ) {
            return false;
        }
        if !name.is_empty()
            && (helper_names(&self.lang.clone(), &name)
                || matches!(
                    name.as_str(),
                    "uniTypeParts"
                        | "uniTypeNameCompatible"
                        | "uniCheckType"
                        | "UniTypeParts"
                        | "UniTypeNameCompatible"
                        | "UniCheckType"
                        | "uni_type_parts"
                        | "uni_type_name_compatible"
                        | "uni_check_type"
                        | "uniActualType"
                        | "uni_actual_type"
                )
                || name.starts_with("uni_")
                || name.starts_with("uni")
                || name.starts_with("Uni"))
        {
            return true;
        }
        return false;
        Default::default()
    }
}

// 💡 processLine は波括弧言語の1行（論理行）を変換する
impl RevCtx {
    #[allow(
        unused_mut,
        unused_parens,
        unused_labels,
        unreachable_code,
        unused_assignments
    )]
    fn process_line(&mut self, mut content: String) -> Result<(), String> {
        content = trim_space(&content.clone());
        if (content.clone() == "") {
            return Ok(());
        }
        self.check_import_line(&content)?;
        if self.is_import_line(&content) {
            return Ok(());
        }
        // 💡 ディレクティブ・前置部
        'lp123: for re in DIRECTIVE_RES.iter() {
            let mut re = re;
            if re_match(re, &content.clone()) {
                if (content.clone().starts_with("#define") && content.clone().contains("(")) {
                    return Err(
                        self.errf(format!("関数形式マクロは未対応です: {}", content.clone()))
                    );
                }
                return Ok(());
            }
        }
        if self.is_prelude_line(&content.clone()) {
            if (brace_delta(&content.clone()) > 0) {
                self.skip_depth = self.depth;
                self.depth += brace_delta(&content.clone());
                if (self.depth <= self.skip_depth) {
                    self.skip_depth = (-1);
                }
            }
            return Ok(());
        }
        // 💡 Swift の _ = 形式
        if ((self.lang.clone() == "swift") && content.clone().starts_with("_ = ")) {
            content = format!(
                "_uniDiscard = {}",
                trim_space(&(slice_from(&content.clone(), 4)))
            );
        }
        // 💡 ブロック終了・else・catch
        if ((content.clone() == "}") || (content.clone() == "};")) {
            if (self.depth <= 0) {
                return Err(self.errf("余分な }} があります".to_string()));
            }
            if let Some(sw) = self.switches.last().cloned() {
                if sw.started && self.depth == sw.depth_before + 2 {
                    self.close_block();
                    if let Some(last) = self.switches.last_mut() {
                        last.started = false;
                    }
                    return Ok(());
                }
                if self.depth == sw.depth_before + 1 {
                    self.switches.pop();
                    self.close_block();
                    return Ok(());
                }
            }
            self.close_block();
            return Ok(());
        }
        if (content.clone().starts_with("} else") || content.clone().starts_with("else")) {
            return self.process_else(&content.clone());
        }
        if (content.clone().starts_with("} catch") || content.clone().starts_with("catch")) {
            return self.process_catch(&content.clone());
        }
        if (content.clone().contains("finally")
            && (content.clone().starts_with("}") || content.clone().starts_with("finally")))
        {
            return self.process_finally(&content.clone());
        }
        match self.process_switch(&content.clone()) {
            Ok(true) => return Ok(()),
            Ok(false) => {}
            Err(e) => return Err(e),
        }
        if content.clone().starts_with("} while") {
            return Err(self.errf("do-while は未対応です".to_string()));
        }
        if ((self.lang.clone() == "typescript")
            && (re_match("^(?:export\\s+)?interface\\s+\\w+", &content.clone())
                || re_match(
                    "^(?:export\\s+)?type\\s+\\w+(<[^>]*>)?\\s*=",
                    &content.clone(),
                )))
        {
            if (brace_delta(&content.clone()) > 0) {
                self.skip_depth = self.depth;
                self.depth += brace_delta(&content.clone());
                if (self.depth <= self.skip_depth) {
                    self.skip_depth = (-1);
                }
            }
            return Ok(());
        }
        // 💡 範囲外の文
        let mut m = re_captures(UNSUPPORTED_STMT_RE, &content.clone());
        if !m.clone().is_empty() {
            // 💡 生成コードの struct 等は前置部として処理済み
            if (!(((self.lang.clone() == "cpp") && content.clone().starts_with("struct"))
                && self.generated))
            {
                return Err(self.errf(format!(
                    "{} は未対応です: {}",
                    trim_space(&(m.clone()[1_usize].clone())),
                    content.clone()
                )));
            }
        }
        if ((self.lang.clone() == "kotlin")
            && re_match("^object\\s+\\w+\\s*(\\{|:)", &content.clone()))
        {
            return Err(self.errf(format!("object 宣言は未対応です: {}", content.clone())));
        }
        if (content.clone().starts_with("do {") || (content.clone() == "do{")) {
            if (self.lang.clone() == "swift") {
                self.open_block("try {".to_string(), None);
                return self.process_rest(trim_space(
                    &(slice_from(&content.clone(), (index_str(&content.clone(), "{") + 1))),
                ));
            }
            return Err(self.errf("do-while は未対応です".to_string()));
        }
        // 💡 クラス宣言
        let (mut ok, mut err) = split_result(self.process_class(&content.clone()));
        if (ok || err.clone().is_some()) {
            return err.clone().map_or(Ok(()), Err);
        }
        // 💡 関数・メソッド宣言
        let (mut ok, mut err) = split_result(self.process_fn(&content.clone()));
        if (ok || err.clone().is_some()) {
            return err.clone().map_or(Ok(()), Err);
        }
        // 💡 制御構文
        let (mut ok, mut err) = split_result(self.process_control(&content.clone()));
        if (ok || err.clone().is_some()) {
            return err.clone().map_or(Ok(()), Err);
        }
        // 💡 クラス直下のフィールド宣言
        if self.in_class_direct() {
            let (mut ok, mut err) = split_result(self.process_field(&content.clone()));
            if (ok || err.clone().is_some()) {
                return err.clone().map_or(Ok(()), Err);
            }
        }
        // 💡 宣言
        let (mut ok, mut err) = split_result(self.process_decl(&content.clone()));
        if (ok || err.clone().is_some()) {
            return err.clone().map_or(Ok(()), Err);
        }
        return self.process_stmt(&content.clone());
        Ok(())
    }
}

// 💡 processFinally は } finally { / finally { を UniLang finally へ変換する
impl RevCtx {
    fn process_finally(&mut self, content: &str) -> Result<(), String> {
        let mut rest = content.to_string();
        let mut closed = false;
        if rest.starts_with('}') {
            self.depth -= 1;
            rest = rest[1..].trim().to_string();
            closed = true;
        }
        if !rest.starts_with("finally") {
            return Err(self.errf(format!("finally の形式が未対応です: {}", content)));
        }
        let tail = rest["finally".len()..].trim().to_string();
        if !tail.starts_with('{') {
            return Err(self.errf(format!("finally の形式が未対応です: {}", content)));
        }
        if closed {
            self.emit("} finally {");
        } else {
            self.emit("finally {");
        }
        self.depth += 1;
        self.process_rest(tail[1..].trim().to_string())
    }

    // 💡 processSwitch は switch/match/when と case/default/arm を変換する
    fn process_switch(&mut self, content: &str) -> Result<bool, String> {
        // 💡 arm（switch 直下）
        if let Some(sw) = self.switches.last() {
            if self.depth == sw.depth_before + 1 && self.process_arm(content)? {
                return Ok(true);
            }
        }
        for kw in ["switch", "match", "when"] {
            if content == kw
                || content.starts_with(&format!("{} ", kw))
                || content.starts_with(&format!("{}(", kw))
            {
                let tail = content[kw.len()..].trim().to_string();
                let (cond, body) = self.split_cond_body(tail)?;
                let cond_uni = self.expr(cond)?;
                self.switches.push(RevSwitch {
                    depth_before: self.depth,
                    started: false,
                });
                self.emit(&format!("switch {} {{", cond_uni));
                self.depth += 1;
                if body.starts_with('\u{1}') {
                    return Err(self.errf(format!("switch 本体がありません: {}", content)));
                }
                self.process_rest(body)?;
                return Ok(true);
            }
        }
        // 💡 struct/impl/trait/interface は class として変換する
        let m = re_captures(
            r"^(?:pub\s+|public\s+|private\s+|internal\s+|final\s+|open\s+|abstract\s+|data\s+|sealed\s+)*(?:struct|trait|interface)\s+(\w+)(<[^>]*>)?(?:\s*:\s*([\w,\s<>]+))?\s*\{(.*)$",
            content,
        );
        if !m.is_empty() {
            let name = m[1].clone();
            let mut header = format!("class {}{}", name, m[2]);
            if !m[3].is_empty() {
                let first = m[3].split(',').next().unwrap_or("").trim().to_string();
                let first = re_replace_all(r"<.*>$", &first, "");
                if re_match(IDENT_RE, &first) {
                    header += &format!(" extends {}", first);
                }
            }
            header += " {";
            self.class_stack.push(RevClass {
                name: name.clone(),
                depth_before: self.depth,
            });
            self.class_fields.entry(name.clone()).or_default();
            self.class_methods.entry(name).or_default();
            self.emit(&header);
            self.depth += 1;
            self.process_rest(m[4].clone())?;
            return Ok(true);
        }
        let m = re_captures(
            r"^impl(?:<[^>]*>)?\s+(?:[\w<>]+\s+for\s+)?(\w+)(?:<[^>]*>)?\s*\{(.*)$",
            content,
        );
        if !m.is_empty() {
            let name = m[1].clone();
            self.class_stack.push(RevClass {
                name: name.clone(),
                depth_before: self.depth,
            });
            self.class_fields.entry(name.clone()).or_default();
            self.class_methods.entry(name.clone()).or_default();
            self.emit(&format!("class {} {{", name));
            self.depth += 1;
            self.process_rest(m[2].clone())?;
            return Ok(true);
        }
        Ok(false)
    }

    // 💡 processArm は case/default/match arm を変換する
    fn process_arm(&mut self, content: &str) -> Result<bool, String> {
        let mut vals: Vec<String> = Vec::new();
        let mut def = false;
        #[allow(unused_assignments)]
        let mut rest = String::new();
        let m = re_captures(r"^(?:case|when)\s+(.+?)\s*(?::|=>|->)?\s*(\{.*)?$", content);
        if !m.is_empty() && !m[1].contains('=') {
            rest = m[2].clone();
            for v in split_top(&m[1], b',') {
                let v = trim_suffix(v.trim(), ":").trim().to_string();
                if v == "_" || v == "else" || v == "default" {
                    def = true;
                    continue;
                }
                vals.push(self.expr(v)?);
            }
        } else {
            let m = re_captures(r"^(?:default|else|_)\s*(?::|=>|->)?\s*(\{.*)?$", content);
            if !m.is_empty() {
                def = true;
                rest = m[1].clone();
            } else if let Some(idx) = content.find("=>") {
                if idx == 0 {
                    return Ok(false);
                }
                let pat = content[..idx].trim().to_string();
                rest = content[idx + 2..].trim().to_string();
                for v in split_top(&pat, b'|') {
                    let v = v.trim().to_string();
                    if v == "_" {
                        def = true;
                        continue;
                    }
                    vals.push(self.expr(v)?);
                }
                if !rest.starts_with('{') {
                    // 💡 arm 本体が単一式
                    let stmt = trim_suffix(&rest, ",");
                    rest = format!("{{ {} }}", stmt);
                }
            } else if self.lang == "kotlin" {
                let Some(idx) = content.find("->") else {
                    return Ok(false);
                };
                if idx == 0 {
                    return Ok(false);
                }
                let pat = content[..idx].trim().to_string();
                rest = content[idx + 2..].trim().to_string();
                if pat == "else" {
                    def = true;
                } else {
                    for v in split_top(&pat, b',') {
                        vals.push(self.expr(v.trim().to_string())?);
                    }
                }
                if !rest.starts_with('{') {
                    rest = format!("{{ {} }}", trim_suffix(&rest, ","));
                }
            } else {
                return Ok(false);
            }
        }
        if self.switches.last().map(|sw| sw.started).unwrap_or(false) {
            self.close_block();
        }
        if def && vals.is_empty() {
            self.emit("default {");
        } else {
            self.emit(&format!("case {} {{", vals.join(", ")));
        }
        self.depth += 1;
        if let Some(last) = self.switches.last_mut() {
            last.started = true;
        }
        let rest = rest.trim().to_string();
        if let Some(after) = rest.strip_prefix('{') {
            return self.process_rest(after.trim().to_string()).map(|_| true);
        }
        if !rest.is_empty() {
            return self.process_line(rest).map(|_| true);
        }
        Ok(true)
    }
}

// 💡 processElse は else / else if を処理する
impl RevCtx {
    #[allow(
        unused_mut,
        unused_parens,
        unused_labels,
        unreachable_code,
        unused_assignments
    )]
    fn process_else(&mut self, content: &str) -> Result<(), String> {
        let mut rest = content.to_string();
        let mut prefix = "".to_string();
        if rest.clone().starts_with("}") {
            // 💡 古典的 for の増分があれば else 前に挿入する（通常は無い）
            if (((self.loops.len() as i64) > 0)
                && (self.loops[((self.loops.len() as i64) - 1) as usize]
                    .clone()
                    .depth_before
                    == (self.depth - 1)))
            {
                self.loops.truncate(self.loops.len() - 1);
            }
            self.depth -= 1;
            prefix = "} ".to_string();
            rest = trim_space(&(slice_from(&rest.clone(), 1)));
        }
        // 💡 else if / elseif
        'lp124: for kw in vec![
            "else if".to_string(),
            "elseif".to_string(),
            "else".to_string(),
        ]
        .into_iter()
        {
            let mut kw = kw;
            if ((((rest.clone() == kw.clone()) || rest.clone().starts_with(&(kw.clone() + " ")))
                || rest.clone().starts_with(&(kw.clone() + "(")))
                || rest.clone().starts_with(&(kw.clone() + " {")))
            {
                let mut tail = trim_space(&(slice_from(&rest.clone(), (kw.clone().len() as i64))));
                if (kw.clone() == "else") {
                    if (!tail.clone().starts_with("{")) {
                        // 💡 else 文; 形式
                        self.emit(&(prefix.clone() + "else {"));
                        self.depth += 1;
                        let mut err = split_unit(self.process_line(strip_semi(&tail.clone())));
                        if err.clone().is_some() {
                            return err.clone().map_or(Ok(()), Err);
                        }
                        self.close_block();
                        return Ok(());
                    }
                    self.emit(&(prefix.clone() + "else {"));
                    self.depth += 1;
                    return self.process_rest(trim_space(&(slice_from(&tail.clone(), 1))));
                }
                let (mut cond, mut body, mut err) =
                    split_result2(self.split_cond_body(tail.clone()));
                if err.clone().is_some() {
                    return err.clone().map_or(Ok(()), Err);
                }
                let (mut cond_uni, mut err) = split_result(self.expr(cond.clone()));
                if err.clone().is_some() {
                    return err.clone().map_or(Ok(()), Err);
                }
                self.emit(&(((prefix.clone() + "else if ") + &cond_uni.clone()) + " {"));
                self.depth += 1;
                if body.clone().starts_with("\u{1}") {
                    let mut stmt = trim_space(&(slice_from(&body.clone(), 1)));
                    if (stmt.clone() != "") {
                        let mut err = split_unit(self.process_line(strip_semi(&stmt.clone())));
                        if err.clone().is_some() {
                            return err.clone().map_or(Ok(()), Err);
                        }
                    }
                    self.close_block();
                    return Ok(());
                }
                return self.process_rest(body.clone());
            }
        }
        return Err(self.errf(format!("else の形式が未対応です: {}", content)));
        Ok(())
    }
}

// 💡 processCatch は catch 節を処理する
impl RevCtx {
    #[allow(
        unused_mut,
        unused_parens,
        unused_labels,
        unreachable_code,
        unused_assignments
    )]
    fn process_catch(&mut self, content: &str) -> Result<(), String> {
        let mut rest = content.to_string();
        let mut closed = false;
        if rest.clone().starts_with("}") {
            self.depth -= 1;
            rest = trim_space(&(slice_from(&rest.clone(), 1)));
            closed = true;
        }
        if (!rest.clone().starts_with("catch")) {
            return Err(self.errf(format!("catch の形式が未対応です: {}", content)));
        }
        let mut tail = trim_space(&(slice_from(&rest.clone(), ("catch".len() as i64))));
        let mut var_name = "_e".to_string();
        let mut body = "".to_string();
        if tail.clone().starts_with("(") {
            let mut end = matching_close(&tail.clone(), 0);
            if (end < 0) {
                return Err(self.errf("catch の括弧が閉じていません".to_string()));
            }
            let mut inner = trim_space(&(slice_str(&tail.clone(), 1, end)));
            body = trim_space(&(slice_from(&tail.clone(), (end + 1))));
            var_name = catch_var_name(inner.clone());
        } else if tail.clone().starts_with("let ") {
            // 💡 Swift: catch let e { / catch let e as SomeError {
            let mut fields = fields_str(&tail.clone());
            if ((fields.clone().len() as i64) >= 2) {
                var_name = fields.clone()[1_usize].clone();
            }
            let mut idx = index_str(&tail.clone(), "{");
            if (idx >= 0) {
                body = trim_space(&(slice_from(&tail.clone(), idx)));
            }
        } else if tail.clone().starts_with("{") {
            body = tail.clone();
        } else {
            // 💡 catch e { 形式（書き換え済み生成コード）
            let mut fields = fields_str(&tail.clone());
            if (((fields.clone().len() as i64) >= 1)
                && re_match(IDENT_RE, &(fields.clone()[0_usize].clone())))
            {
                var_name = fields.clone()[0_usize].clone();
            }
            let mut idx = index_str(&tail.clone(), "{");
            if (idx >= 0) {
                body = trim_space(&(slice_from(&tail.clone(), idx)));
            }
        }
        if (!body.clone().starts_with("{")) {
            return Err(self.errf(format!("catch の形式が未対応です: {}", content)));
        }
        self.declared.insert(var_name.clone(), true);
        if closed {
            self.emit(&(("} catch ".to_string() + &var_name.clone()) + " {"));
        } else {
            self.emit(&(("catch ".to_string() + &var_name.clone()) + " {"));
        }
        self.depth += 1;
        return self.process_rest(trim_space(&(slice_from(&body.clone(), 1))));
        Ok(())
    }
}

// 💡 catchVarName は catch 括弧内から変数名を取り出す
#[allow(
    unused_mut,
    unused_parens,
    unused_labels,
    unreachable_code,
    unused_assignments
)]
fn catch_var_name(mut inner: String) -> String {
    inner = trim_space(&inner.clone());
    if ((inner.clone() == "") || (inner.clone() == "...")) {
        return "_e".to_string();
    }
    // 💡 Kotlin: e: Exception
    let mut idx = index_str(&inner.clone(), ":");
    if (idx >= 0) {
        let mut name = trim_space(&(slice_to(&inner.clone(), idx)));
        if re_match(IDENT_RE, &name.clone()) {
            return name.clone();
        }
    }
    inner = trim_prefix(&inner.clone(), "$");
    let mut fields = fields_str(&(replace_all_str(&inner.clone(), "&", " ")));
    if ((fields.clone().len() as i64) == 1) {
        if re_match(IDENT_RE, &(fields.clone()[0_usize].clone())) {
            return fields.clone()[0_usize].clone();
        }
        return "_e".to_string();
    }
    let mut last = trim_prefix(
        &(fields.clone()[((fields.clone().len() as i64) - 1) as usize].clone()),
        "$",
    );
    if re_match(IDENT_RE, &last.clone()) {
        return last.clone();
    }
    return "_e".to_string();
    Default::default()
}

// 💡 splitCondBody は条件部と { 以降の本体を分ける
impl RevCtx {
    #[allow(
        unused_mut,
        unused_parens,
        unused_labels,
        unreachable_code,
        unused_assignments
    )]
    fn split_cond_body(&mut self, mut tail: String) -> Result<(String, String), String> {
        tail = trim_space(&tail.clone());
        if tail.clone().starts_with("(") {
            let mut end = matching_close(&tail.clone(), 0);
            if (end < 0) {
                return Err(self.errf("条件の括弧が閉じていません".to_string()));
            }
            let mut cond = slice_str(&tail.clone(), 1, end);
            let mut rest = trim_space(&(slice_from(&tail.clone(), (end + 1))));
            if rest.clone().starts_with("{") {
                return Ok((cond.clone(), trim_space(&(slice_from(&rest.clone(), 1)))));
            }
            // 💡 括弧なし本体は呼び出し側で扱うため印を付ける
            return Ok((cond.clone(), ("\u{1}".to_string() + &rest.clone())));
        }
        let mut idx = index_str(&tail.clone(), "{");
        if (idx < 0) {
            return Ok((tail.clone(), "\u{1}".to_string()));
        }
        return Ok((
            trim_space(&(slice_to(&tail.clone(), idx))),
            trim_space(&(slice_from(&tail.clone(), (idx + 1)))),
        ));
        Ok(Default::default())
    }
}

// 📌 クラス・関数宣言
// 💡 processClass はクラス宣言を処理する
impl RevCtx {
    #[allow(
        unused_mut,
        unused_parens,
        unused_labels,
        unreachable_code,
        unused_assignments
    )]
    fn process_class(&mut self, content: &str) -> Result<bool, String> {
        let (mut re, mut ok) = match class_re(&self.lang) {
            Some(v) => (v, true),
            None => ("", false),
        };
        if (!ok) {
            if (content).starts_with("class ") {
                return Err(self.errf(format!("class は未対応です（{}）", self.lang.clone())));
            }
            return Ok(false);
        }
        let mut m = re_captures(re, content);
        if m.clone().is_empty() {
            if (re_match("\\bclass\\s+\\w+", content) && (!(content).contains("="))) {
                return Err(self.errf(format!("クラス宣言の形式が未対応です: {}", content)));
            }
            return Ok(false);
        }
        let mut name = m.clone()[1_usize].clone();
        let mut parent = "".to_string();
        let mut rest = "".to_string();
        let mut inject_init = String::new();
        'sw125: {
            match self.lang.as_str() {
                "typescript" | "java" => {
                    parent = m.clone()[3_usize].clone();
                    rest = m.clone()[4_usize].clone();
                }
                "csharp" => {
                    if (m.clone()[3_usize].clone() != "") {
                        // 💡 基底クラスとインターフェースの区別は先頭を親とみなす
                        let mut first = trim_space(
                            &(split_str(&(m.clone()[3_usize].clone()), ",")[0_usize].clone()),
                        );
                        first = re_replace_all("<.*>$", &first.clone(), "");
                        if re_match(IDENT_RE, &first.clone()) {
                            parent = first.clone();
                        }
                    }
                    rest = m.clone()[4_usize].clone();
                }
                "kotlin" => {
                    parent = m.clone()[5_usize].clone();
                    rest = m.clone()[9_usize].clone();
                    // 💡 主コンストラクタの引数はフィールドとして初期化する
                    if (m.clone()[4_usize].clone() != "") {
                        let (mut params, mut err) =
                            split_result(self.parse_params(m.clone()[4_usize].clone()));
                        if err.clone().is_some() {
                            return err.clone().map_or(Ok(true), Err);
                        }
                        let mut assigns: Vec<String> = Vec::new();
                        'lp126: for p in params.clone().into_iter() {
                            let mut p = p;
                            assigns.push((("this.".to_string() + &p.clone()) + " = ") + &p.clone());
                            if self
                                .class_fields
                                .get(&(name.clone()))
                                .cloned()
                                .unwrap_or_default()
                                .is_empty()
                            {
                                self.class_fields
                                    .insert(name.clone(), std::collections::HashMap::new());
                            }
                            self.class_fields
                                .entry(name.clone())
                                .or_default()
                                .insert(p.clone(), true);
                        }
                        let mut super_call = "".to_string();
                        if ((parent.clone() != "") && (m.clone()[7_usize].clone() != "")) {
                            let (mut args, mut err) =
                                split_result(self.expr_list(m.clone()[7_usize].clone()));
                            if err.clone().is_some() {
                                return err.clone().map_or(Ok(true), Err);
                            }
                            super_call = (("super.init(".to_string() + &args.clone()) + "); ");
                        }
                        inject_init = ((((("fn init(".to_string() + &((params).join(", ")))
                            + ") { ")
                            + &super_call.clone())
                            + &((assigns).join("; ")))
                            + " }");
                    }
                }
                "swift" => {
                    if (m.clone()[3_usize].clone() != "") {
                        let mut first = trim_space(
                            &(split_str(&(m.clone()[3_usize].clone()), ",")[0_usize].clone()),
                        );
                        if re_match(IDENT_RE, &first.clone()) {
                            parent = first.clone();
                        }
                    }
                    rest = m.clone()[4_usize].clone();
                }
                "php" => {
                    parent = m.clone()[2_usize].clone();
                    rest = m.clone()[3_usize].clone();
                }
                "cpp" => {
                    parent = m.clone()[2_usize].clone();
                    rest = m.clone()[3_usize].clone();
                }
                _ => {}
            }
        }
        let mut type_params = "".to_string();
        if (((self.lang.clone() != "php") && (self.lang.clone() != "cpp"))
            && ((m.clone().len() as i64) > 2))
        {
            type_params = m.clone()[2_usize].clone();
        }
        let mut header = (("class ".to_string() + &name.clone()) + &type_params.clone());
        if (parent.clone() != "") {
            header.push_str(&(" extends ".to_string() + &parent.clone()));
        }
        header.push_str(" {");
        self.class_stack.push(RevClass {
            name: name.clone(),
            depth_before: self.depth,
        });
        if self
            .class_fields
            .get(&(name.clone()))
            .cloned()
            .unwrap_or_default()
            .is_empty()
        {
            self.class_fields
                .insert(name.clone(), std::collections::HashMap::new());
        }
        if self
            .class_methods
            .get(&(name.clone()))
            .cloned()
            .unwrap_or_default()
            .is_empty()
        {
            self.class_methods
                .insert(name.clone(), std::collections::HashMap::new());
        }
        self.emit(&header.clone());
        self.ruby_class_out_idx = self.out.len() - 1;
        self.depth += 1;
        if (inject_init.clone() != "") {
            self.emit(&inject_init.clone());
        }
        if ((self.lang.clone() == "kotlin") && (!(content).contains("{"))) {
            // 💡 本体なしクラス
            self.close_block();
            return Ok(true);
        }
        return self.process_rest(rest.clone()).map(|_| true);
        Ok(Default::default())
    }
}

// 💡 exprList は引数列を変換する
impl RevCtx {
    #[allow(
        unused_mut,
        unused_parens,
        unused_labels,
        unreachable_code,
        unused_assignments
    )]
    fn expr_list(&mut self, mut s: String) -> Result<String, String> {
        s = trim_space(&s.clone());
        if (s.clone() == "") {
            return Ok("".to_string());
        }
        let mut out: Vec<String> = Vec::new();
        'lp127: for a in split_top(&s.clone(), b',').into_iter() {
            let mut a = a;
            let (mut v, mut err) = split_result(self.expr(a.clone()));
            if err.clone().is_some() {
                return err.clone().map_or(Ok("".to_string()), Err);
            }
            out.push(v.clone());
        }
        return Ok((out).join(", "));
        Ok(Default::default())
    }
}

// 💡 processFn は関数・メソッド宣言を処理する
impl RevCtx {
    #[allow(
        unused_mut,
        unused_parens,
        unused_labels,
        unreachable_code,
        unused_assignments
    )]
    fn process_fn(&mut self, content: &str) -> Result<bool, String> {
        let (mut h, mut ok, mut err) = split_result2(self.parse_fn_header(content));
        if err.clone().is_some() {
            return err.clone().map_or(Ok(true), Err);
        }
        if (!ok) {
            return Ok(false);
        }
        if (h.clone().as_ref().unwrap().name.clone() == "_proto") {
            return Ok(true);
        }
        let (mut params, mut err) =
            split_result(self.parse_params(h.clone().as_ref().unwrap().params.clone()));
        if err.clone().is_some() {
            return err.clone().map_or(Ok(true), Err);
        }
        let mut name = h.clone().as_ref().unwrap().name.clone();
        if self.in_class_direct() {
            let mut cls = self.class_stack[((self.class_stack.len() as i64) - 1) as usize]
                .clone()
                .name
                .clone();
            if ((((name.clone() == cls.clone()) || (name.clone() == "constructor"))
                || (name.clone() == "__construct"))
                || (name.clone() == "init"))
            {
                name = "init".to_string();
            }
        }
        if self.in_class_direct() {
            let mut cls = self.class_stack[((self.class_stack.len() as i64) - 1) as usize]
                .clone()
                .name
                .clone();
            if self
                .class_methods
                .get(&(cls.clone()))
                .cloned()
                .unwrap_or_default()
                .is_empty()
            {
                self.class_methods
                    .insert(cls.clone(), std::collections::HashMap::new());
            }
            self.class_methods
                .entry(cls.clone())
                .or_default()
                .insert(name.clone(), true);
        }
        let mut prefix = "fn ".to_string();
        if h.clone().as_ref().unwrap().async_ {
            prefix = "async fn ".to_string();
        }
        if h.as_ref().unwrap().is_static && self.in_class_direct() {
            prefix = format!("static {}", prefix);
        }
        let mut header = (((((prefix.clone() + &name.clone())
            + &(h.clone().as_ref().unwrap().type_params.clone()))
            + "(")
            + &((params).join(", ")))
            + ") {");
        if (h.clone().as_ref().unwrap().single_expr.clone() != "") {
            let (mut v, mut err) =
                split_result(self.expr(h.clone().as_ref().unwrap().single_expr.clone()));
            if err.clone().is_some() {
                return err.clone().map_or(Ok(true), Err);
            }
            self.emit(
                &(((((((prefix.clone() + &name.clone())
                    + &(h.clone().as_ref().unwrap().type_params.clone()))
                    + "(")
                    + &((params).join(", ")))
                    + ") { return ")
                    + &v.clone())
                    + " }"),
            );
            return Ok(true);
        }
        let mut scope = RevScope {
            depth_before: self.depth,
            names: std::collections::HashMap::new(),
            class_name: String::new(),
        };
        if let Some(i) = name.find('_') {
            if i > 0
                && self
                    .dispatch
                    .contains_key(&format!("{}.{}", &name[..i], &name[i + 1..]))
            {
                scope.class_name = name[..i].to_string();
            }
        }
        if self.in_class_direct() {
            scope.class_name = self
                .class_stack
                .last()
                .map(|c| c.name.clone())
                .unwrap_or_default();
        }
        'lp128: for p in params.clone().into_iter() {
            let mut p = p;
            scope.names.insert(p.clone(), true);
        }
        self.fn_scopes.push(scope.clone());
        self.cur_fn = name.clone();
        self.open_block(header.clone(), None);
        if (h.clone().as_ref().unwrap().inject.clone() != "") {
            self.emit(&(h.clone().as_ref().unwrap().inject.clone()));
        }
        return self
            .process_rest(h.clone().as_ref().unwrap().rest.clone())
            .map(|_| true);
        Ok(Default::default())
    }
}

// 💡 parseFnHeader は各言語の関数ヘッダを解析する
impl RevCtx {
    #[allow(
        unused_mut,
        unused_parens,
        unused_labels,
        unreachable_code,
        unused_assignments
    )]
    fn parse_fn_header(&mut self, content: &str) -> Result<(Option<FnHeader>, bool), String> {
        'sw129: {
            match self.lang.as_str() {
                "typescript" => {
                    let mut m = re_captures("^(?:export\\s+)?(async\\s+)?function\\s+(\\w+)(<[^>]*>)?\\s*\\((.*)\\)\\s*(?::\\s*[\\w<>\\[\\]| ]+)?\\s*\\{(.*)$", content);
                    if !m.clone().is_empty() {
                        return Ok((
                            Some(FnHeader {
                                name: m.clone()[2_usize].clone(),
                                params: m.clone()[4_usize].clone(),
                                type_params: m.clone()[3_usize].clone(),
                                async_: (m.clone()[1_usize].clone() != ""),
                                rest: m.clone()[5_usize].clone(),
                                ..Default::default()
                            }),
                            true,
                        ));
                    }
                    if ((content).contains("function") && (content).contains("(")) {
                        return Err(self.errf(format!("関数宣言の形式が未対応です: {}", content)));
                    }
                    if self.in_class_direct() {
                        let mut m = re_captures("^(?:public\\s+|private\\s+|protected\\s+|readonly\\s+|override\\s+|abstract\\s+)*(static\\s+)?(async\\s+)?(\\w+)(<[^>]*>)?\\s*\\((.*)\\)\\s*(?::\\s*[\\w<>\\[\\]| ]+)?\\s*\\{(.*)$", content);
                        if !m.clone().is_empty() {
                            if is_control_keyword(&(m.clone()[3_usize].clone())) {
                                return Ok((None, false));
                            }
                            let mut h = FnHeader {
                                name: m.clone()[3_usize].clone(),
                                params: m.clone()[5_usize].clone(),
                                type_params: m.clone()[4_usize].clone(),
                                async_: (m.clone()[2_usize].clone() != ""),
                                rest: m.clone()[6_usize].clone(),
                                is_static: (m.clone()[1_usize].clone() != ""),
                                ..Default::default()
                            };
                            // 💡 コンストラクタ引数プロパティはフィールド初期化へ
                            if (m.clone()[3_usize].clone() == "constructor") {
                                let mut assigns: Vec<String> = Vec::new();
                                'lp130: for p in
                                    split_top(&(m.clone()[5_usize].clone()), b',').into_iter()
                                {
                                    let mut p = p;
                                    p = trim_space(&p.clone());
                                    'lp131: for mod_ in vec![
                                        "public ".to_string(),
                                        "private ".to_string(),
                                        "protected ".to_string(),
                                        "readonly ".to_string(),
                                    ]
                                    .into_iter()
                                    {
                                        let mut mod_ = mod_;
                                        if p.clone().starts_with(&mod_.clone()) {
                                            let mut nm = trim_space(
                                                &(split_n_str(
                                                    &(trim_prefix(&p.clone(), &mod_.clone())),
                                                    ":",
                                                    2,
                                                )[0_usize]
                                                    .clone()),
                                            );
                                            assigns.push(
                                                ((("this.".to_string() + &nm.clone()) + " = ")
                                                    + &nm.clone()),
                                            );
                                        }
                                    }
                                }
                                h.inject = (assigns).join("; ");
                                if (h.clone().inject.clone() != "") {
                                    h.inject.push(';');
                                    // 💡 注入文は1行で出すため末尾の ; を落とす
                                    h.inject = trim_suffix(&(h.clone().inject.clone()), ";");
                                }
                            }
                            return Ok((Some(h.clone()), true));
                        }
                    }
                }
                "php" => {
                    let mut m = re_captures("^(?:public\\s+|private\\s+|protected\\s+)?(static\\s+)?(?:abstract\\s+|final\\s+)?(async\\s+)?function\\s+(\\w+)\\s*\\((.*)\\)\\s*(?::\\s*\\??[\\w|]+)?\\s*\\{(.*)$", content);
                    if !m.clone().is_empty() {
                        return Ok((
                            Some(FnHeader {
                                name: m.clone()[3_usize].clone(),
                                params: m.clone()[4_usize].clone(),
                                rest: m.clone()[5_usize].clone(),
                                is_static: (m.clone()[1_usize].clone() != ""),
                                async_: (m.clone()[2_usize].clone() != ""),
                                ..Default::default()
                            }),
                            true,
                        ));
                    }
                    if (content).contains("function") {
                        return Err(
                            self.errf(format!("無名関数・クロージャは未対応です: {}", content))
                        );
                    }
                }
                "rust" => {
                    let mut m = re_captures("^(?:pub(?:\\([^)]*\\))?\\s+)?(async\\s+)?fn\\s+(\\w+)(<[^>]*>)?\\s*\\((.*)\\)\\s*(?:->\\s*[^{]+)?\\s*\\{(.*)$", content);
                    if !m.clone().is_empty() {
                        return Ok((
                            Some(FnHeader {
                                name: m.clone()[2_usize].clone(),
                                params: m.clone()[4_usize].clone(),
                                type_params: m.clone()[3_usize].clone(),
                                async_: (m.clone()[1_usize].clone() != ""),
                                rest: m.clone()[5_usize].clone(),
                                ..Default::default()
                            }),
                            true,
                        ));
                    }
                    if ((content).starts_with("fn ") || (content).starts_with("pub fn")) {
                        return Err(self.errf(format!("関数宣言の形式が未対応です: {}", content)));
                    }
                }
                "kotlin" => {
                    let mut m = re_captures("^(?:override\\s+|open\\s+|private\\s+|public\\s+|internal\\s+|protected\\s+|final\\s+|abstract\\s+)*(suspend\\s+)?fun\\s+(<[^>]*>)?\\s*(\\w+)\\s*\\((.*)\\)\\s*(?::\\s*[\\w<>\\[\\], ?]+)?\\s*(?:\\{(.*)|=\\s*(.+))$", content);
                    if !m.clone().is_empty() {
                        return Ok((
                            Some(FnHeader {
                                name: m.clone()[3_usize].clone(),
                                params: m.clone()[4_usize].clone(),
                                type_params: m.clone()[2_usize].clone(),
                                async_: (m.clone()[1_usize].clone() != ""),
                                rest: m.clone()[5_usize].clone(),
                                single_expr: m.clone()[6_usize].clone(),
                                ..Default::default()
                            }),
                            true,
                        ));
                    }
                    let mut m = re_captures(
                        "^constructor\\s*\\((.*)\\)\\s*(?::\\s*super\\((.*)\\))?\\s*\\{(.*)$",
                        content,
                    );
                    if (!m.clone().is_empty() && self.in_class_direct()) {
                        let mut h = FnHeader {
                            name: "init".to_string(),
                            params: m.clone()[1_usize].clone(),
                            rest: m.clone()[3_usize].clone(),
                            ..Default::default()
                        };
                        if (m.clone()[2_usize].clone() != "") {
                            let (mut args, mut err) =
                                split_result(self.expr_list(m.clone()[2_usize].clone()));
                            if err.clone().is_some() {
                                return err.clone().map_or(Ok((None, true)), Err);
                            }
                            h.inject = (("super.init(".to_string() + &args.clone()) + ")");
                        }
                        return Ok((Some(h.clone()), true));
                    }
                    if (content).starts_with("fun ") {
                        return Err(self.errf(format!("関数宣言の形式が未対応です: {}", content)));
                    }
                }
                "swift" => {
                    let mut m = re_captures("^(?:override\\s+|final\\s+|public\\s+|private\\s+|internal\\s+|fileprivate\\s+|open\\s+|class\\s+|static\\s+)*func\\s+(\\w+)(<[^>]*>)?\\s*\\((.*)\\)\\s*(async\\s*)?(?:throws\\s*)?(?:->\\s*[^{]+)?\\s*\\{(.*)$", content);
                    if !m.clone().is_empty() {
                        let mut is_static =
                            ((content).contains("static func") || (content).contains("class func"));
                        return Ok((
                            Some(FnHeader {
                                name: m.clone()[1_usize].clone(),
                                params: m.clone()[3_usize].clone(),
                                type_params: m.clone()[2_usize].clone(),
                                async_: (m.clone()[4_usize].clone() != ""),
                                rest: m.clone()[5_usize].clone(),
                                is_static,
                                ..Default::default()
                            }),
                            true,
                        ));
                    }
                    let mut m = re_captures("^(?:public\\s+|private\\s+|internal\\s+|override\\s+|convenience\\s+|required\\s+)*init\\??\\s*\\((.*)\\)\\s*\\{(.*)$", content);
                    if (!m.clone().is_empty() && self.in_class_direct()) {
                        return Ok((
                            Some(FnHeader {
                                name: "init".to_string(),
                                params: m.clone()[1_usize].clone(),
                                rest: m.clone()[2_usize].clone(),
                                ..Default::default()
                            }),
                            true,
                        ));
                    }
                    if ((content).starts_with("func ") || (content).starts_with("deinit")) {
                        return Err(self.errf(format!("関数宣言の形式が未対応です: {}", content)));
                    }
                }
                "java" | "csharp" | "c" | "cpp" => {
                    return self.parse_c_family_fn(content);
                }
                _ => {}
            }
        }
        return Ok((None, false));
        Ok(Default::default())
    }
}

#[allow(
    unused_mut,
    unused_parens,
    unused_labels,
    unreachable_code,
    unused_assignments
)]
fn is_control_keyword(s: &str) -> bool {
    'sw132: {
        match s {
            "if" | "for" | "while" | "switch" | "catch" | "return" | "throw" | "new" => {
                return true;
            }
            _ => {}
        }
    }
    return false;
    Default::default()
}

// 💡 parseCFamilyFn は Java/C#/C/C++ の関数ヘッダを解析する
impl RevCtx {
    #[allow(
        unused_mut,
        unused_parens,
        unused_labels,
        unreachable_code,
        unused_assignments
    )]
    fn parse_c_family_fn(&mut self, content: &str) -> Result<(Option<FnHeader>, bool), String> {
        // 💡 コンストラクタ（戻り値型なし、クラス直下）
        if self.in_class_direct() {
            let mut cls = self.class_stack[((self.class_stack.len() as i64) - 1) as usize]
                .clone()
                .name
                .clone();
            let mut re = (("^(?:public\\s+|private\\s+|protected\\s+|internal\\s+)*".to_string() + &(regex::escape(&cls.clone()))) + "\\s*\\(([^)]*)\\)\\s*(?::\\s*(?:base|super)\\(([^)]*)\\))?\\s*(?::\\s*([^{]+))?\\s*\\{(.*)$");
            let mut m = re_captures(&re, content);
            if !m.clone().is_empty() {
                let mut h = FnHeader {
                    name: "init".to_string(),
                    params: m.clone()[1_usize].clone(),
                    rest: m.clone()[4_usize].clone(),
                    ..Default::default()
                };
                let mut injects: Vec<String> = Vec::new();
                if (m.clone()[2_usize].clone() != "") {
                    let (mut args, mut err) =
                        split_result(self.expr_list(m.clone()[2_usize].clone()));
                    if err.clone().is_some() {
                        return err.clone().map_or(Ok((None, true)), Err);
                    }
                    injects.push(("super.init(".to_string() + &args.clone()) + ")");
                }
                if ((m.clone()[3_usize].clone() != "") && (self.lang.clone() == "cpp")) {
                    // 💡 メンバ初期化子リスト
                    'lp133: for init in split_top(&(m.clone()[3_usize].clone()), b',').into_iter() {
                        let mut init = init;
                        init = trim_space(&init.clone());
                        let mut mm = re_captures("^(\\w+)\\s*\\((.*)\\)$", &init.clone());
                        if !mm.clone().is_empty() {
                            if (mm.clone()[1_usize].clone() == cls.clone()) {
                                continue 'lp133;
                            }
                            let (mut v, mut err) =
                                split_result(self.expr(mm.clone()[2_usize].clone()));
                            if err.clone().is_some() {
                                return err.clone().map_or(Ok((None, true)), Err);
                            }
                            // 💡 親クラス名の初期化子は super.init として扱う
                            if ((((mm.clone()[1_usize].clone().len() as i64) > 0)
                                && (byte_at(&(mm.clone()[1_usize].clone()), 0) >= b'A'))
                                && (byte_at(&(mm.clone()[1_usize].clone()), 0) <= b'Z'))
                            {
                                let (mut args, mut err) =
                                    split_result(self.expr_list(mm.clone()[2_usize].clone()));
                                if err.clone().is_some() {
                                    return err.clone().map_or(Ok((None, true)), Err);
                                }
                                injects.push(("super.init(".to_string() + &args.clone()) + ")");
                            } else {
                                injects.push(
                                    ((("this.".to_string() + &(mm.clone()[1_usize].clone()))
                                        + " = ")
                                        + &v.clone()),
                                );
                            }
                        }
                    }
                }
                h.inject = (injects).join("; ");
                return Ok((Some(h.clone()), true));
            }
            if (content).starts_with("~") {
                return Err(self.errf(format!("デストラクタは未対応です: {}", content)));
            }
        }
        // 💡 通常の関数: 修飾子 戻り値型 名前(引数) { / 一行本体
        let mut re = "^((?:public|private|protected|internal|static|final|virtual|override|sealed|abstract|async|extern|inline|constexpr|friend)\\s+)*(?:<([^>]*)>\\s+)?([\\w:]+(?:<[^;{}]*>)?(?:\\[\\])?\\*?\\s*&?)\\s+(\\w+)\\s*\\((.*)\\)\\s*(?:const\\s*)?(?:override\\s*)?(?:throws\\s+[\\w,\\s]+)?\\s*\\{(.*)$";
        let mut m = re_captures(re, content);
        if m.clone().is_empty() {
            // 💡 プロトタイプ宣言（C/C++）は読み飛ばす
            if ((self.lang.clone() == "c") || (self.lang.clone() == "cpp")) {
                let mut m = re_captures("^(?:static\\s+|extern\\s+)?(?:void|int|long|double|float|bool|char|size_t|unsigned|std::[\\w:<>]+|[A-Z]\\w*)\\s*\\*?\\s+(\\w+)\\s*\\((.*)\\);$", content);
                if ((!m.clone().is_empty() && (!is_control_keyword(&(m.clone()[1_usize].clone()))))
                    && looks_like_prototype_params(m.clone()[2_usize].clone()))
                {
                    return Ok((
                        Some(FnHeader {
                            name: "_proto".to_string(),
                            params: "".to_string(),
                            single_expr: "null".to_string(),
                            rest: "".to_string(),
                            ..Default::default()
                        }),
                        true,
                    ));
                }
            }
            return Ok((None, false));
        }
        let mut mods = m.clone()[1_usize].clone();
        let mut ret_type = trim_space(&(m.clone()[3_usize].clone()));
        let mut name = m.clone()[4_usize].clone();
        if (is_control_keyword(&name.clone()) || is_control_keyword(&ret_type.clone())) {
            return Ok((None, false));
        }
        // 💡 宣言文（Type name = ...）や代入を関数と誤認しない
        if (!(content).contains("{")) {
            return Ok((None, false));
        }
        let mut h = FnHeader {
            name: name.clone(),
            params: m.clone()[5_usize].clone(),
            rest: m.clone()[6_usize].clone(),
            is_static: mods.clone().contains("static"),
            async_: mods.clone().contains("async"),
            ..Default::default()
        };
        if (m.clone()[2_usize].clone() != "") {
            h.type_params = (("<".to_string() + &(m.clone()[2_usize].clone())) + ">");
        }
        if (ret_type.clone().contains("*") && (!self.generated)) {
            return Err(self.errf(format!("ポインタ戻り値は未対応です: {}", content)));
        }
        return Ok((Some(h.clone()), true));
        Ok(Default::default())
    }
}

// 💡 looksLikePrototypeParams は引数列が宣言らしく見えるか調べる
#[allow(
    unused_mut,
    unused_parens,
    unused_labels,
    unreachable_code,
    unused_assignments
)]
fn looks_like_prototype_params(mut params: String) -> bool {
    params = trim_space(&params.clone());
    if ((params.clone() == "") || (params.clone() == "void")) {
        return true;
    }
    if contains_any(&params.clone(), "\"'") {
        return false;
    }
    'lp134: for p in split_top(&params.clone(), b',').into_iter() {
        let mut p = p;
        p = trim_space(&p.clone());
        if (p.clone() == "...") {
            continue 'lp134;
        }
        let mut fields = fields_str(&p.clone());
        if ((fields.clone().len() as i64) >= 2) {
            continue 'lp134;
        }
        // 💡 型のみの引数 int / V / std::string 等
        if re_match("^(?:void|int|long|double|float|bool|char|size_t|unsigned|std::[\\w:<>]+|[A-Z]\\w*|\\w+\\*|\\w+&)$", &p.clone()) {
            continue 'lp134;
        }
        return false;
    }
    return true;
    Default::default()
}

// 📌 制御構文
// 💡 rangeExpr は 0..n / 0 until n 等を range() へ変換する
impl RevCtx {
    #[allow(
        unused_mut,
        unused_parens,
        unused_labels,
        unreachable_code,
        unused_assignments
    )]
    fn range_expr(&mut self, mut iter: String) -> Result<(String, bool), String> {
        iter = trim_space(&(unwrap_outer(iter.clone())));
        let mut m = re_captures("^0\\s*(\\.\\.<|\\.\\.|until)\\s*(.+)$", &iter.clone());
        if !m.clone().is_empty() {
            let (mut v, mut err) = split_result(self.expr(m.clone()[2_usize].clone()));
            if err.clone().is_some() {
                return err.clone().map_or(Ok(("".to_string(), true)), Err);
            }
            // 💡 Kotlin の .. は終端を含む
            if ((self.lang.clone() == "kotlin") && (m.clone()[1_usize].clone() == "..")) {
                return Ok(((("range((".to_string() + &v.clone()) + ") + 1)"), true));
            }
            return Ok(((("range(".to_string() + &v.clone()) + ")"), true));
        }
        let mut m = re_captures("^0\\s*(?:\\.\\.=|\\.\\.\\.)\\s*(\\d+)$", &iter.clone());
        if !m.clone().is_empty() {
            let (mut n, _) = split_result(atoi(&(m.clone()[1_usize].clone())));
            return Ok((format!("range({})", (n + 1)), true));
        }
        let mut m = re_captures("^(.+)\\.indices$", &iter.clone());
        if !m.clone().is_empty() {
            let (mut v, mut err) = split_result(self.expr(m.clone()[1_usize].clone()));
            return err.clone().map_or(
                Ok(((("range(len(".to_string() + &v.clone()) + "))"), true)),
                Err,
            );
        }
        if (iter.clone().contains("..") || iter.clone().contains("until")) {
            return Err(self.errf(format!(
                "0 始まり以外の範囲式は未対応です: {}",
                iter.clone()
            )));
        }
        return Ok(("".to_string(), false));
        Ok(Default::default())
    }
}

// 💡 processControl は if/while/for/foreach/try を処理する
impl RevCtx {
    #[allow(
        unused_mut,
        unused_parens,
        unused_labels,
        unreachable_code,
        unused_assignments
    )]
    fn process_control(&mut self, content: &str) -> Result<bool, String> {
        // 💡 try
        let mut m = re_captures("^try\\s*\\{(.*)$", content);
        if !m.clone().is_empty() {
            self.open_block("try {".to_string(), None);
            return self.process_rest(m.clone()[1_usize].clone()).map(|_| true);
        }
        if ((content).starts_with("try ") || (content).starts_with("try(")) {
            return Err(self.errf(format!("try-with-resources 等は未対応です: {}", content)));
        }
        // 💡 if / while
        'lp135: for kw in vec!["if".to_string(), "while".to_string()].into_iter() {
            let mut kw = kw;
            if (((content == kw.clone()) || (content).starts_with(&(kw.clone() + " ")))
                || (content).starts_with(&(kw.clone() + "(")))
            {
                let mut tail = trim_space(&(slice_from(content, (kw.clone().len() as i64))));
                let (mut cond, mut body, mut err) =
                    split_result2(self.split_cond_body(tail.clone()));
                if err.clone().is_some() {
                    return err.clone().map_or(Ok(true), Err);
                }
                let (mut cond_uni, mut err) = split_result(self.expr(cond.clone()));
                if err.clone().is_some() {
                    return err.clone().map_or(Ok(true), Err);
                }
                if body.clone().starts_with("\u{1}") {
                    // 💡 括弧なし本体（単文）
                    let mut stmt = trim_space(&(slice_from(&body.clone(), 1)));
                    let mut inc = "".to_string();
                    if (kw.clone() == "while") {
                        self.open_block(
                            (("while ".to_string() + &cond_uni.clone()) + " {"),
                            Some(inc.clone()),
                        );
                    } else {
                        self.open_block((("if ".to_string() + &cond_uni.clone()) + " {"), None);
                    }
                    if (stmt.clone() != "") {
                        let mut err = split_unit(self.process_line(strip_semi(&stmt.clone())));
                        if err.clone().is_some() {
                            return err.clone().map_or(Ok(true), Err);
                        }
                    }
                    self.close_block();
                    return Ok(true);
                }
                if (kw.clone() == "while") {
                    let mut inc = "".to_string();
                    self.open_block(
                        (("while ".to_string() + &cond_uni.clone()) + " {"),
                        Some(inc.clone()),
                    );
                } else {
                    self.open_block((("if ".to_string() + &cond_uni.clone()) + " {"), None);
                }
                return self.process_rest(body.clone()).map(|_| true);
            }
        }
        // 💡 for / foreach
        if ((((content).starts_with("for ") || (content).starts_with("for("))
            || (content).starts_with("foreach "))
            || (content).starts_with("foreach("))
        {
            return self.process_for(content).map(|_| true);
        }
        return Ok(false);
        Ok(Default::default())
    }
}

// 💡 processFor は各種 for を処理する
impl RevCtx {
    #[allow(
        unused_mut,
        unused_parens,
        unused_labels,
        unreachable_code,
        unused_assignments
    )]
    fn process_for(&mut self, content: &str) -> Result<(), String> {
        let mut kw = "for".to_string();
        if (content).starts_with("foreach") {
            kw = "foreach".to_string();
        }
        let mut tail = trim_space(&(slice_from(content, (kw.clone().len() as i64))));
        let mut header = String::new();
        let mut body = String::new();
        let mut no_brace = false;
        if tail.clone().starts_with("(") {
            let mut end = matching_close(&tail.clone(), 0);
            if (end < 0) {
                return Err(self.errf("for の括弧が閉じていません".to_string()));
            }
            header = trim_space(&(slice_str(&tail.clone(), 1, end)));
            let mut rest = trim_space(&(slice_from(&tail.clone(), (end + 1))));
            if rest.clone().starts_with("{") {
                body = trim_space(&(slice_from(&rest.clone(), 1)));
            } else {
                body = rest.clone();
                no_brace = true;
            }
        } else {
            let mut idx = index_str(&tail.clone(), "{");
            if (idx < 0) {
                return Err(self.errf(format!("for の形式が未対応です: {}", content)));
            }
            header = trim_space(&(slice_to(&tail.clone(), idx)));
            body = trim_space(&(slice_from(&tail.clone(), (idx + 1))));
        }
        // 💡 古典的 for (init; cond; inc)
        let mut parts = split_top(&header.clone(), b';');
        if ((parts.clone().len() as i64) == 3) {
            let mut init = trim_space(&(parts.clone()[0_usize].clone()));
            let mut cond = trim_space(&(parts.clone()[1_usize].clone()));
            let mut inc_raw = trim_space(&(parts.clone()[2_usize].clone()));
            if (init.clone() != "") {
                let mut err = split_unit(self.process_line(init.clone()));
                if err.clone().is_some() {
                    return err.clone().map_or(Ok(()), Err);
                }
            }
            let mut cond_uni = "true".to_string();
            if (cond.clone() != "") {
                let (mut v, mut err) = split_result(self.expr(cond.clone()));
                if err.clone().is_some() {
                    return err.clone().map_or(Ok(()), Err);
                }
                cond_uni = v.clone();
            }
            let (mut inc, mut err) = split_result(self.stmt_string(inc_raw.clone()));
            if err.clone().is_some() {
                return err.clone().map_or(Ok(()), Err);
            }
            self.open_block(
                (("while ".to_string() + &cond_uni.clone()) + " {"),
                Some(inc.clone()),
            );
            if no_brace {
                if !body.is_empty() {
                    let mut err = split_unit(self.process_line(strip_semi(&body)));
                    if err.is_some() {
                        return err.map_or(Ok(()), Err);
                    }
                }
                self.close_block();
                return Ok(());
            }
            return self.process_rest(body.clone());
        }
        // 💡 要素反復の形式を言語別に読む
        let mut var_name = String::new();
        let mut iter = String::new();
        'sw136: {
            match self.lang.as_str() {
                "typescript" => {
                    let mut m = re_captures(
                        "^(?:let|const|var)\\s+(\\w+)\\s+of\\s+(.+)$",
                        &header.clone(),
                    );
                    if m.clone().is_empty() {
                        if header.clone().contains(" in ") {
                            return Err(
                                self.errf(format!("for-in（キー反復）は未対応です: {}", content))
                            );
                        }
                        return Err(self.errf(format!("for の形式が未対応です: {}", content)));
                    }
                    var_name = m.clone()[1_usize].clone();
                    iter = m.clone()[2_usize].clone();
                }
                "php" => {
                    let mut m = re_captures("^(.+?)\\s+as\\s+\\$(\\w+)$", &header.clone());
                    if m.clone().is_empty() {
                        if header.clone().contains("=>") {
                            return Err(
                                self.errf(format!("キー付き foreach は未対応です: {}", content))
                            );
                        }
                        return Err(self.errf(format!("foreach の形式が未対応です: {}", content)));
                    }
                    iter = m.clone()[1_usize].clone();
                    var_name = m.clone()[2_usize].clone();
                }
                "java" => {
                    let mut m = re_captures(
                        "^[\\w<>\\[\\], ?]+\\s+(\\w+)\\s*:\\s*(.+)$",
                        &header.clone(),
                    );
                    if m.clone().is_empty() {
                        return Err(self.errf(format!("for の形式が未対応です: {}", content)));
                    }
                    var_name = m.clone()[1_usize].clone();
                    iter = m.clone()[2_usize].clone();
                }
                "csharp" => {
                    let mut m = re_captures(
                        "^(?:var|[\\w<>\\[\\]]+)\\s+(\\w+)\\s+in\\s+(.+)$",
                        &header.clone(),
                    );
                    if m.clone().is_empty() {
                        return Err(self.errf(format!("foreach の形式が未対応です: {}", content)));
                    }
                    var_name = m.clone()[1_usize].clone();
                    iter = m.clone()[2_usize].clone();
                }
                "cpp" => {
                    let mut m = re_captures(
                        "^(?:auto|[\\w:<>]+)\\s*&?\\s*(\\w+)\\s*:\\s*(.+)$",
                        &header.clone(),
                    );
                    if m.clone().is_empty() {
                        return Err(self.errf(format!("for の形式が未対応です: {}", content)));
                    }
                    var_name = m.clone()[1_usize].clone();
                    iter = m.clone()[2_usize].clone();
                }
                _ => {
                    // 💡 Rust/Kotlin/Swift: for x in xs
                    let mut m = re_captures(
                        "^(?:let\\s+|var\\s+)?(\\w+)\\s+in\\s+(.+)$",
                        &header.clone(),
                    );
                    if m.clone().is_empty() {
                        if header.clone().contains("(") {
                            return Err(
                                self.errf(format!("タプル分解の for は未対応です: {}", content))
                            );
                        }
                        return Err(self.errf(format!("for の形式が未対応です: {}", content)));
                    }
                    var_name = m.clone()[1_usize].clone();
                    iter = m.clone()[2_usize].clone();
                }
            }
        }
        self.declared.insert(var_name.clone(), true);
        // 💡 生成コードの _itemN 経由の反復は本体先頭の代入で変数名が決まる
        let mut iter_uni = "".to_string();
        let (mut r, mut ok, mut err) = split_result2(self.range_expr(iter.clone()));
        if err.clone().is_some() {
            return err.clone().map_or(Ok(()), Err);
        } else if ok {
            iter_uni = r.clone();
        } else {
            self.in_for_iter = true;
            let (mut v, mut err) = split_result(self.expr(iter.clone()));
            self.in_for_iter = false;
            if err.clone().is_some() {
                return err.clone().map_or(Ok(()), Err);
            }
            iter_uni = v.clone();
            // 💡 list(xs) 等のラップは expr 側で外れている
            iter_uni = trim_prefix(&iter_uni.clone(), "list(");
        }
        let mut inc = "".to_string();
        self.open_block(
            (((("for ".to_string() + &var_name.clone()) + " in ") + &iter_uni.clone()) + " {"),
            Some(inc.clone()),
        );
        if no_brace {
            if !body.is_empty() {
                let mut err = split_unit(self.process_line(strip_semi(&body)));
                if err.is_some() {
                    return err.map_or(Ok(()), Err);
                }
            }
            self.close_block();
            return Ok(());
        }
        return self.process_rest(body.clone());
        Ok(())
    }
}

// 📌 フィールド・宣言
// 💡 processField はクラス直下のフィールド宣言を処理する
impl RevCtx {
    #[allow(
        unused_mut,
        unused_parens,
        unused_labels,
        unreachable_code,
        unused_assignments
    )]
    fn process_field(&mut self, content: &str) -> Result<bool, String> {
        let s = strip_semi(content);
        let m = re_captures(
            r"^(?:public|private|protected|internal)\s+[\w<>\[\]?]+\s+(\w+)\s*\{\s*(?:get|set)\b",
            content,
        );
        if !m.is_empty() {
            if let Some(cls) = self.class_stack.last().map(|c| c.name.clone()) {
                self.class_fields
                    .entry(cls)
                    .or_default()
                    .insert(m[1].clone(), true);
            }
            return Ok(true);
        }
        let (mut fname, mut init, mut has_init, mut is_field) =
            (String::new(), String::new(), false, false);
        match self.lang.as_str() {
            "typescript" => {
                let m = re_captures(
                    r"^(?:public\s+|private\s+|protected\s+|readonly\s+|static\s+|declare\s+)*(\w+)[?!]?(?:\s*:\s*[^=]+)?(?:\s*=\s*(.+))?$",
                    &s,
                );
                if !m.is_empty() {
                    fname = m[1].clone();
                    init = m.get(2).cloned().unwrap_or_default();
                    has_init = !init.is_empty();
                    is_field = true;
                }
            }
            "php" => {
                let mut m = re_captures(
                    r"^(?:public|private|protected|var)(?:\s+static)?(?:\s+\??[\w|]+)?\s+\$(\w+)(?:\s*=\s*(.+))?$",
                    &s,
                );
                if m.is_empty() {
                    m = re_captures(
                        r"^static\s+(?:public|private|protected)?(?:\s+\??[\w|]+)?\s+\$(\w+)(?:\s*=\s*(.+))?$",
                        &s,
                    );
                }
                if !m.is_empty() {
                    fname = m[1].clone();
                    init = m.get(2).cloned().unwrap_or_default();
                    has_init = !init.is_empty();
                    is_field = true;
                }
            }
            "kotlin" => {
                let m = re_captures(
                    r"^(?:private\s+|public\s+|protected\s+|internal\s+|lateinit\s+|const\s+|open\s+|final\s+|override\s+)*(?:var|val)\s+(\w+)(?:\s*:\s*[^=]+)?(?:\s*=\s*(.+))?$",
                    &s,
                );
                if !m.is_empty() {
                    fname = m[1].clone();
                    init = m.get(2).cloned().unwrap_or_default();
                    has_init = !init.is_empty();
                    is_field = true;
                }
            }
            "swift" => {
                let m = re_captures(
                    r"^(?:public\s+|private\s+|internal\s+|fileprivate\s+|final\s+|lazy\s+|static\s+|class\s+|weak\s+|unowned\s+)*(?:var|let)\s+(\w+)(?:\s*:\s*[^=]+)?(?:\s*=\s*(.+))?$",
                    &s,
                );
                if !m.is_empty() {
                    fname = m[1].clone();
                    init = m.get(2).cloned().unwrap_or_default();
                    has_init = !init.is_empty();
                    is_field = true;
                }
            }
            "java" | "csharp" | "c" | "cpp" => {
                let m = re_captures(
                    r"^(?:public\s+|private\s+|protected\s+|internal\s+|static\s+|final\s+|const\s+|volatile\s+|transient\s+|readonly\s+|sealed\s+|new\s+)*[\w:]+(?:<[^>]*>)?(?:\[\])?\s*\*?\s*&?\s*(\w+)(?:\[\d*\])?(?:\s*=\s*(.+))?$",
                    &s,
                );
                if !m.is_empty() {
                    fname = m[1].clone();
                    init = m.get(2).cloned().unwrap_or_default();
                    has_init = !init.is_empty();
                    is_field = true;
                }
            }
            "rust" => {
                let m = re_captures(r"^(?:pub(?:\([^)]*\))?\s+)?(\w+)\s*:\s*[\w<>\[\], &]+$", &s);
                if !m.is_empty() {
                    fname = m[1].clone();
                    is_field = true;
                }
            }
            _ => {}
        }
        if !is_field || fname.is_empty() {
            if top_level_index(&s, b'=') >= 0
                && re_match(
                    r"^(?:public|private|protected|internal|var|let|val|readonly|final|const|static)\b",
                    &s,
                )
                && !s.contains('(')
            {
                return Err(self.errf(format!("フィールド初期化子の形式が未対応です: {}", content)));
            }
            return Ok(false);
        }
        let cls = self
            .class_stack
            .last()
            .map(|c| c.name.clone())
            .unwrap_or_default();
        if !cls.is_empty() {
            self.class_fields
                .entry(cls.clone())
                .or_default()
                .insert(fname.clone(), true);
        }
        let is_static = re_match(r"\bstatic\b", &s)
            || (self.lang == "swift" && re_match(r"\bclass\s+(?:var|let)\b", &s));
        if is_static && self.lang == "php" && !cls.is_empty() {
            self.static_fields
                .insert(format!("{}_{}", cls, fname), format!("{}.{}", cls, fname));
        }
        let is_private = re_match(r"\bprivate\b", &s) && !fname.starts_with("_uni_priv");
        let mut prefix = String::new();
        if is_private {
            prefix.push_str("private ");
        }
        if is_static {
            prefix.push_str("static ");
        }
        prefix.push_str("let ");
        let init_trim = init.trim().to_string();
        let null_init =
            !has_init || matches!(init_trim.as_str(), "null" | "nil" | "None" | "undefined");
        if null_init {
            if is_static {
                let mut raw = String::new();
                for key in [
                    format!("{}.{}", cls, fname),
                    format!("{}_{}", cls, fname),
                    fname.clone(),
                ] {
                    if let Some(v) = self.static_inits.get(&key) {
                        if !v.is_empty() {
                            raw = v.clone();
                            break;
                        }
                    }
                }
                if !raw.is_empty() {
                    let v = self.expr(raw)?;
                    self.emit(&format!("{}{} = {}", prefix, fname, v));
                } else {
                    self.emit(&format!("{}{} = null", prefix, fname));
                }
            } else {
                self.emit(&format!("{}{}", prefix, fname));
            }
            return Ok(true);
        }
        let v = self.decl_rhs(init_trim)?;
        self.emit(&format!("{}{} = {}", prefix, fname, v));
        Ok(true)
    }
}

// 💡 processDecl は変数宣言を処理する
impl RevCtx {
    #[allow(
        unused_mut,
        unused_parens,
        unused_labels,
        unreachable_code,
        unused_assignments
    )]
    fn process_decl(&mut self, content: &str) -> Result<bool, String> {
        let mut s = strip_semi(content);
        'sw138: {
            match self.lang.as_str() {
                "typescript" => {
                    let mut m = re_captures("^(?:let|const|var)\\s+(.+)$", &s.clone());
                    if m.clone().is_empty() {
                        return Ok(false);
                    }
                    let decl_parts = if m[1].contains("Record<")
                        || m[1].contains("Array<")
                        || m[1].contains("Map<")
                    {
                        vec![m[1].clone()]
                    } else {
                        split_top(&m[1], b',')
                    };
                    'lp139: for part in decl_parts.into_iter() {
                        let mut part = part;
                        part = trim_space(&part.clone());
                        let mut dm = re_captures(
                            "^(\\w+)(?:\\s*:\\s*[^=]+)?(?:\\s*=\\s*(.+))?$",
                            &part.clone(),
                        );
                        if dm.clone().is_empty() {
                            return Err(self.errf(format!("変数宣言が未対応です: {}", content)));
                        }
                        let mut err = split_unit(self.emit_decl(
                            &(dm.clone()[1_usize].clone()),
                            &(dm.clone()[2_usize].clone()),
                        ));
                        if err.clone().is_some() {
                            return err.clone().map_or(Ok(true), Err);
                        }
                    }
                    return Ok(true);
                }
                "rust" => {
                    let mut m = re_captures(
                        "^let\\s+(?:mut\\s+)?(\\w+)(?:\\s*:\\s*[^=]+)?(?:\\s*=\\s*(.+))?$",
                        &s.clone(),
                    );
                    if m.clone().is_empty() {
                        if s.clone().starts_with("let ") {
                            return Err(self
                                .errf(format!("変数宣言が未対応です（分割代入等）: {}", content)));
                        }
                        return Ok(false);
                    }
                    if (m.clone()[1_usize].clone() == "_") {
                        if (m.clone()[2_usize].clone() != "") {
                            let (mut v, mut err) =
                                split_result(self.expr(m.clone()[2_usize].clone()));
                            if err.clone().is_some() {
                                return err.clone().map_or(Ok(true), Err);
                            }
                            self.emit(&v.clone());
                        }
                        return Ok(true);
                    }
                    return self
                        .emit_decl(&(m.clone()[1_usize].clone()), &(m.clone()[2_usize].clone()))
                        .map(|_| true);
                }
                "kotlin" | "swift" => {
                    let mut m = re_captures(
                        "^(?:var|let|val)\\s+(\\w+)(?:\\s*:\\s*[^=]+)?(?:\\s*=\\s*(.+))?$",
                        &s.clone(),
                    );
                    if m.clone().is_empty() {
                        if re_match("^(?:var|let|val)\\s", &s.clone()) {
                            return Err(self
                                .errf(format!("変数宣言が未対応です（分割代入等）: {}", content)));
                        }
                        return Ok(false);
                    }
                    return self
                        .emit_decl(&(m.clone()[1_usize].clone()), &(m.clone()[2_usize].clone()))
                        .map(|_| true);
                }
                "php" => {
                    return Ok(false);
                }
                _ => {
                    // 💡 Java/C#/C/C++
                    // 💡 C++ のスタックオブジェクト宣言 Dog dog("Pochi"); / Dog dog;
                    if (self.lang.clone() == "cpp") {
                        let mut m =
                            re_captures("^([A-Z]\\w*)\\s+(\\w+)(?:\\((.*)\\))?$", &s.clone());
                        if !m.clone().is_empty() && m[1] != "V" {
                            let mut args = "".to_string();
                            if (m.clone()[3_usize].clone() != "") {
                                let (mut v, mut err) =
                                    split_result(self.expr_list(m.clone()[3_usize].clone()));
                                if err.clone().is_some() {
                                    return err.clone().map_or(Ok(true), Err);
                                }
                                args = v.clone();
                            }
                            return self
                                .emit_decl(
                                    &(m.clone()[2_usize].clone()),
                                    &(((m.clone()[1_usize].clone() + "(") + &args.clone()) + ")"),
                                )
                                .map(|_| true);
                        }
                    }
                    let mut m = re_captures(TYPE_DECL_RE, &s.clone());
                    if !m.clone().is_empty() {
                        // 💡 関数呼び出しや代入との誤認を避ける
                        if (m.clone()[2_usize].clone()).contains("(") {
                            return Ok(false);
                        }
                        return self
                            .emit_decl(&(m.clone()[2_usize].clone()), &(m.clone()[4_usize].clone()))
                            .map(|_| true);
                    }
                    // 💡 ポインタ宣言
                    if re_match("^\\w+\\s*\\*\\s*\\w+", &s.clone()) {
                        if (s.clone().starts_with("char*") || s.clone().starts_with("const char*"))
                        {
                            let mut m = re_captures(
                                "^(?:const\\s+)?char\\*\\s+(\\w+)(?:\\s*=\\s*(.+))?$",
                                &s.clone(),
                            );
                            if !m.clone().is_empty() {
                                return self
                                    .emit_decl(
                                        &(m.clone()[1_usize].clone()),
                                        &(m.clone()[2_usize].clone()),
                                    )
                                    .map(|_| true);
                            }
                        }
                        return Err(self.errf(format!("ポインタ宣言は未対応です: {}", content)));
                    }
                    return Ok(false);
                }
            }
        }
        Ok(Default::default())
    }
}

// 💡 emitDecl は let 宣言を出す
impl RevCtx {
    #[allow(
        unused_mut,
        unused_parens,
        unused_labels,
        unreachable_code,
        unused_assignments
    )]
    fn emit_decl(&mut self, name: &str, rhs: &str) -> Result<(), String> {
        self.declared.insert(name.to_string(), true);
        if ((self.fn_scopes.len() as i64) > 0) {
            self.fn_scopes
                .last_mut()
                .unwrap()
                .names
                .insert(name.to_string(), true);
        }
        if matches!(trim_space(rhs).as_str(), "" | "null" | "nil" | "None") {
            if let Some(raw) = self.static_inits.get(name).cloned() {
                if !raw.is_empty() {
                    let v = self.expr(raw)?;
                    self.emit(&format!("let {} = {}", name, v));
                    return Ok(());
                }
            }
            self.emit(&(("let ".to_string() + name) + " = null"));
            return Ok(());
        }
        // 💡 Rust struct リテラル Point { x: 3 } → Point() + フィールド代入
        if self.lang == "rust" {
            let m = re_captures(r"^(\w+)\s*\{(.*)\}$", rhs.trim());
            if !m.is_empty() && m[2].contains(':') {
                self.track_var_class(name, format!("{}()", m[1]));
                self.emit(&format!("let {} = {}()", name, m[1]));
                for part in split_top(&m[2], b',') {
                    let part = part.trim();
                    if part.is_empty() {
                        continue;
                    }
                    let Some((k, v)) = part.split_once(':') else {
                        return Err(
                            self.errf(format!("struct リテラルの形式が未対応です: {}", rhs))
                        );
                    };
                    let v = self.expr(v.trim().to_string())?;
                    self.emit(&format!("{}.{} = {}", name, k.trim(), v));
                }
                return Ok(());
            }
        }
        let (mut v, mut err) = split_result(self.decl_rhs(rhs.to_string()));
        if err.clone().is_some() {
            return err.clone().map_or(Ok(()), Err);
        }
        self.track_var_class(name, v.clone());
        self.emit(&((("let ".to_string() + name) + " = ") + &v.clone()));
        return Ok(());
        Ok(())
    }
}

// 💡 declRHS は宣言右辺（初期化子リスト等）を変換する
impl RevCtx {
    #[allow(
        unused_mut,
        unused_parens,
        unused_labels,
        unreachable_code,
        unused_assignments
    )]
    fn decl_rhs(&mut self, mut rhs: String) -> Result<String, String> {
        rhs = trim_space(&rhs.clone());
        // 💡 {1, 2, 3} / {{"k", v}} 形式の初期化子（Java/C#/C/C++ のみ。他言語の {} は辞書）
        if (((((((self.lang.clone() == "java") || (self.lang.clone() == "csharp"))
            || (self.lang.clone() == "c"))
            || (self.lang.clone() == "cpp"))
            && rhs.clone().starts_with("{"))
            && rhs.clone().ends_with("}"))
            && (matching_close(&rhs.clone(), 0) == ((rhs.clone().len() as i64) - 1)))
        {
            let mut inner =
                trim_space(&(slice_str(&rhs.clone(), 1, ((rhs.clone().len() as i64) - 1))));
            if (inner.clone() == "") {
                return Ok("[]".to_string());
            }
            let mut parts = split_top(&inner.clone(), b',');
            // 💡 {{"k", v}, ...} は辞書
            if (trim_space(&(parts.clone()[0_usize].clone()))).starts_with("{") {
                let mut pairs: Vec<String> = Vec::new();
                'lp140: for p in parts.clone().into_iter() {
                    let mut p = p;
                    p = trim_space(&p.clone());
                    if (p.clone().starts_with("{") && p.clone().ends_with("}")) {
                        let mut kv = split_top(
                            &(slice_str(&p.clone(), 1, ((p.clone().len() as i64) - 1))),
                            b',',
                        );
                        if ((kv.clone().len() as i64) == 2) {
                            let (mut k, mut err) =
                                split_result(self.expr(kv.clone()[0_usize].clone()));
                            if err.clone().is_some() {
                                return err.clone().map_or(Ok("".to_string()), Err);
                            }
                            let (mut v, mut err) =
                                split_result(self.expr(kv.clone()[1_usize].clone()));
                            if err.clone().is_some() {
                                return err.clone().map_or(Ok("".to_string()), Err);
                            }
                            pairs.push((k.clone() + ": ") + &v.clone());
                            continue 'lp140;
                        }
                    }
                    return Err(self.errf(format!("初期化子の形式が未対応です: {}", rhs.clone())));
                }
                return Ok(("{".to_string() + &((pairs).join(", "))) + "}");
            }
            let mut elems: Vec<String> = Vec::new();
            'lp141: for p in parts.clone().into_iter() {
                let mut p = p;
                let (mut v, mut err) = split_result(self.expr(p.clone()));
                if err.clone().is_some() {
                    return err.clone().map_or(Ok("".to_string()), Err);
                }
                elems.push(v.clone());
            }
            return Ok(("[".to_string() + &((elems).join(", "))) + "]");
        }
        // 💡 new int[]{1, 2} / new List<object>{1, 2} / new ArrayList<>() 等
        let mut m = re_captures(
            "^new\\s+[\\w:]+(?:<[^>]*>)?(?:\\[\\])?\\s*(\\{.*\\})?$",
            &rhs.clone(),
        );
        if !m.clone().is_empty() {
            if (m.clone()[1_usize].clone() != "") {
                return self.decl_rhs(m.clone()[1_usize].clone());
            }
            if (rhs.clone().contains("Map") || rhs.clone().contains("Dictionary")) {
                return Ok("{}".to_string());
            }
            if (((rhs.clone().contains("List") || rhs.clone().contains("Array"))
                || rhs.clone().contains("Vector"))
                || rhs.clone().contains("HashSet"))
            {
                return Ok("[]".to_string());
            }
        }
        if (rhs.clone() == "[:]") {
            return Ok("{}".to_string());
        }
        return self.expr(rhs.clone());
        Ok(Default::default())
    }
}

// 📌 文の処理
// 💡 stmtString は単文を UniLang 文の文字列へ変換する（古典的 for の増分用）
impl RevCtx {
    #[allow(
        unused_mut,
        unused_parens,
        unused_labels,
        unreachable_code,
        unused_assignments
    )]
    fn stmt_string(&mut self, mut s: String) -> Result<String, String> {
        s = trim_space(&s.clone());
        if (s.clone() == "") {
            return Ok("".to_string());
        }
        // 💡 一時的に out へ出して取り出す
        let mut saved = self.out.clone();
        self.out = Vec::new();
        let mut err = split_unit(self.process_line(s.clone()));
        let mut out = self.out.clone();
        self.out = saved.clone();
        if err.clone().is_some() {
            return err.clone().map_or(Ok("".to_string()), Err);
        }
        let mut parts: Vec<String> = Vec::new();
        'lp142: for l in out.clone().into_iter() {
            let mut l = l;
            parts.push(trim_space(&l.clone()));
        }
        return Ok((parts).join("; "));
        Ok(Default::default())
    }
}

// 💡 validTarget は代入先として妥当か調べる
impl RevCtx {
    #[allow(
        unused_mut,
        unused_parens,
        unused_labels,
        unreachable_code,
        unused_assignments
    )]
    fn valid_target(&mut self, mut t: String) -> bool {
        t = trim_space(&t.clone());
        'sw143: {
            match self.lang.as_str() {
                "php" => {
                    t = replace_all_str(&t.clone(), "->", ".");
                    t = replace_all_str(&t.clone(), "$", "");
                }
                "cpp" | "c" => {
                    t = replace_all_str(&t.clone(), "->", ".");
                }
                _ => {}
            }
        }
        return re_match(TARGET_RE, &t.clone());
        Default::default()
    }
}

// 💡 processStmt は宣言・制御以外の文を処理する
impl RevCtx {
    #[allow(
        unused_mut,
        unused_parens,
        unused_labels,
        unreachable_code,
        unused_assignments
    )]
    fn process_stmt(&mut self, content: &str) -> Result<(), String> {
        let mut s = strip_semi(content);
        // 💡 return
        if ((s.clone() == "return") || s.clone().starts_with("return ")) {
            let mut rest = trim_space(&(trim_prefix(&s.clone(), "return")));
            if (rest.clone() == "") {
                self.emit("return null");
                return Ok(());
            }
            let (mut v, mut err) = split_result(self.expr(rest.clone()));
            if err.clone().is_some() {
                return err.clone().map_or(Ok(()), Err);
            }
            self.emit(&("return ".to_string() + &v.clone()));
            return Ok(());
        }
        // 💡 break / continue
        if ((s.clone() == "break") || (s.clone() == "continue")) {
            if (((s.clone() == "continue") && ((self.loops.len() as i64) > 0))
                && (self.loops[((self.loops.len() as i64) - 1) as usize]
                    .clone()
                    .inc
                    .clone()
                    != ""))
            {
                self.emit(
                    &(self.loops[((self.loops.len() as i64) - 1) as usize]
                        .clone()
                        .inc
                        .clone()),
                );
            }
            self.emit(&s.clone());
            return Ok(());
        }
        if (s.clone().starts_with("break ") || s.clone().starts_with("continue ")) {
            return Err(self.errf(format!(
                "ラベル付き break/continue は未対応です: {}",
                content
            )));
        }
        // 💡 throw
        if (s.clone().starts_with("throw ") || (s.clone() == "throw")) {
            let mut rest = trim_space(&(trim_prefix(&s.clone(), "throw")));
            if (rest.clone() == "") {
                return Err(self.errf("再 throw は未対応です".to_string()));
            }
            // 💡 throw new Exception("msg") / throw Exception("msg") 等
            let mut m = re_captures("^(?:new\\s+)?(?:[\\w:]+\\.)?(?:Exception|RuntimeException|runtime_error|Error|UniThrow)\\s*\\((.*)\\)$", &rest.clone());
            if !m.clone().is_empty() {
                let mut inner = trim_space(&(m.clone()[1_usize].clone()));
                inner = trim_prefix(&inner.clone(), "value:");
                inner = trim_space(&inner.clone());
                // 💡 生成コードの throw new RuntimeException(s("boom")) 等
                let (mut v, mut err) = split_result(self.expr(inner.clone()));
                if err.clone().is_some() {
                    return err.clone().map_or(Ok(()), Err);
                }
                self.emit(&("throw ".to_string() + &(unwrap_str_call(v.clone()))));
                return Ok(());
            }
            let (mut v, mut err) = split_result(self.expr(rest.clone()));
            if err.clone().is_some() {
                return err.clone().map_or(Ok(()), Err);
            }
            self.emit(&("throw ".to_string() + &v.clone()));
            return Ok(());
        }
        // 💡 PHP echo / print
        if ((self.lang.clone() == "php")
            && (s.clone().starts_with("echo ") || s.clone().starts_with("print ")))
        {
            let mut rest = trim_space(&(slice_from(&s.clone(), (index_str(&s.clone(), " ") + 1))));
            // 💡 echo expr . "\n"; 生成形
            rest = re_replace_all("\\s*\\.\\s*\"\\\\n\"$", &rest.clone(), "");
            // 💡 echo "caught\n"; 形式の末尾改行も落とす
            let mut m = re_captures("^\"(.*)\\\\n\"$", &rest.clone());
            if !m.clone().is_empty() {
                rest = go_quote(&(m.clone()[1_usize].clone()));
            }
            let (mut v, mut err) = split_result(self.expr(rest.clone()));
            if err.clone().is_some() {
                return err.clone().map_or(Ok(()), Err);
            }
            self.emit(&(("print(".to_string() + &v.clone()) + ")"));
            return Ok(());
        }
        // 💡 C++ cout
        if ((self.lang.clone() == "cpp") && re_match("^(?:std::)?cout\\s*<<", &s.clone())) {
            let mut rest = re_replace_all("^(?:std::)?cout\\s*<<\\s*", &s.clone(), "");
            let mut parts: Vec<String> = Vec::new();
            'lp144: for p in split_shift(&rest.clone()).into_iter() {
                let mut p = p;
                p = trim_space(&p.clone());
                if ((((p.clone() == "std::endl") || (p.clone() == "endl"))
                    || (p.clone() == "\"\\n\""))
                    || (p.clone() == "'\\\\n'"))
                {
                    continue 'lp144;
                }
                let (mut v, mut err) = split_result(self.expr(p.clone()));
                if err.clone().is_some() {
                    return err.clone().map_or(Ok(()), Err);
                }
                parts.push(v.clone());
            }
            if ((parts.clone().len() as i64) == 0) {
                self.emit("print(\"\")");
            } else if ((parts.clone().len() as i64) == 1) {
                self.emit(&(("print(".to_string() + &(parts.clone()[0_usize].clone())) + ")"));
            } else {
                let mut strs: Vec<String> = Vec::new();
                'lp145: for p in parts.clone().into_iter() {
                    let mut p = p;
                    strs.push(("str(".to_string() + &p.clone()) + ")");
                }
                self.emit(&(("print(".to_string() + &((strs).join(" + "))) + ")"));
            }
            return Ok(());
        }
        // 💡 増減
        let mut m = re_captures(INC_DEC_RE, &s.clone());
        if !m.clone().is_empty() {
            let mut op = "+".to_string();
            if (m.clone()[2_usize].clone() == "--") {
                op = "-".to_string();
            }
            let (mut t, mut err) = split_result(self.expr(m.clone()[1_usize].clone()));
            if err.clone().is_some() {
                return err.clone().map_or(Ok(()), Err);
            }
            self.emit(&(((((t.clone() + " = ") + &t.clone()) + " ") + &op.clone()) + " 1"));
            return Ok(());
        }
        let mut m = re_captures(PRE_INC_DEC_RE, &s.clone());
        if !m.clone().is_empty() {
            let mut op = "+".to_string();
            if (m.clone()[1_usize].clone() == "--") {
                op = "-".to_string();
            }
            let (mut t, mut err) = split_result(self.expr(m.clone()[2_usize].clone()));
            if err.clone().is_some() {
                return err.clone().map_or(Ok(()), Err);
            }
            self.emit(&(((((t.clone() + " = ") + &t.clone()) + " ") + &op.clone()) + " 1"));
            return Ok(());
        }
        // 💡 push 系メソッド文は代入へ戻す
        let mut m = re_captures(PUSH_STMT_RE, &s.clone());
        if (!m.clone().is_empty() && (matching_close(&s.clone(), index_str(&s.clone(), "(")) >= 0))
        {
            let mut recv_raw = trim_space(&(m.clone()[1_usize].clone()));
            // 💡 レシーバが単純な形のときだけ対象にする
            if re_match(
                TARGET_RE,
                &(replace_all_str(&(replace_all_str(&recv_raw.clone(), "->", ".")), "$", "")),
            ) {
                let (mut recv, mut err) = split_result(self.expr(recv_raw.clone()));
                if err.clone().is_some() {
                    return err.clone().map_or(Ok(()), Err);
                }
                let (mut arg, mut err) = split_result(self.expr(m.clone()[3_usize].clone()));
                if err.clone().is_some() {
                    return err.clone().map_or(Ok(()), Err);
                }
                self.emit(
                    &(((((recv.clone() + " = push(") + &recv.clone()) + ", ") + &arg.clone())
                        + ")"),
                );
                return Ok(());
            }
        }
        // 💡 複合代入
        let mut m = re_captures(COMPOUND_ASSIGN_RE, &s.clone());
        if (!m.clone().is_empty() && self.valid_target(m.clone()[1_usize].clone())) {
            let mut op = m.clone()[2_usize].clone();
            if (op.clone() == ".") {
                op = "+".to_string();
            }
            let (mut t, mut err) = split_result(self.expr(m.clone()[1_usize].clone()));
            if err.clone().is_some() {
                return err.clone().map_or(Ok(()), Err);
            }
            let (mut v, mut err) = split_result(self.expr(m.clone()[3_usize].clone()));
            if err.clone().is_some() {
                return err.clone().map_or(Ok(()), Err);
            }
            self.emit(
                &(((((((t.clone() + " = ") + &t.clone()) + " ") + &op.clone()) + " (")
                    + &v.clone())
                    + ")"),
            );
            return Ok(());
        }
        // 💡 通常の代入
        let mut m = re_captures(PLAIN_ASSIGN_RE, &s.clone());
        if (!m.clone().is_empty() && self.valid_target(m.clone()[1_usize].clone())) {
            let mut t_raw = trim_space(&(m.clone()[1_usize].clone()));
            let (mut t, mut err) = split_result(self.expr(t_raw.clone()));
            if err.clone().is_some() {
                return err.clone().map_or(Ok(()), Err);
            }
            let (mut v, mut err) = split_result(self.decl_rhs(m.clone()[2_usize].clone()));
            if err.clone().is_some() {
                return err.clone().map_or(Ok(()), Err);
            }
            if self.cur_fn == "init" && v == "null" && !self.class_stack.is_empty() {
                let mm = re_captures(r"^this\.(\w+)$", &t);
                if !mm.is_empty() {
                    let cls = self.class_stack.last().unwrap().name.clone();
                    let depth_before = self.class_stack.last().unwrap().depth_before;
                    let entry = self.class_fields.entry(cls).or_default();
                    if !entry.get(&mm[1]).copied().unwrap_or(false) {
                        entry.insert(mm[1].clone(), true);
                        let out_idx = self.ruby_class_out_idx;
                        let cnt = *self.ruby_inserted.get(&out_idx).unwrap_or(&0);
                        self.ruby_inserted.insert(out_idx, cnt + 1);
                        let pos = out_idx + 1 + cnt;
                        let line = format!(
                            "{}let {}",
                            "    ".repeat((depth_before + 1).max(0) as usize),
                            mm[1]
                        );
                        self.out.insert(pos, line);
                    }
                    return Ok(());
                }
            }
            // 💡 PHP/Ruby 的な初出代入は宣言として扱う（PHP）
            if (((self.lang.clone() == "php") && re_match(IDENT_RE, &t.clone()))
                && (!self.declared.get(&(t.clone())).copied().unwrap_or(false)))
            {
                self.declared.insert(t.clone(), true);
                self.track_var_class(&t.clone(), v.clone());
                self.emit(&((("let ".to_string() + &t.clone()) + " = ") + &v.clone()));
                return Ok(());
            }
            if re_match(IDENT_RE, &t.clone()) {
                self.track_var_class(&t.clone(), v.clone());
            }
            self.emit(&((t.clone() + " = ") + &v.clone()));
            return Ok(());
        }
        // 💡 式文
        let (mut v, mut err) = split_result(self.expr(s.clone()));
        if err.clone().is_some() {
            return err.clone().map_or(Ok(()), Err);
        }
        self.emit(&v.clone());
        return Ok(());
        Ok(())
    }
}

// 💡 splitShift は << で最上位分割する
#[allow(
    unused_mut,
    unused_parens,
    unused_labels,
    unreachable_code,
    unused_assignments
)]
fn split_shift(s: &str) -> Vec<String> {
    let mut parts: Vec<String> = Vec::new();
    let mut depth = 0;
    let mut start = 0;
    let mut i = 0;
    'lp146: loop {
        if !(i < (s.len() as i64)) {
            break;
        }
        let mut c = byte_at(s, i);
        if ((c == b'"') || (c == b'\'')) {
            i += 1;
            'lp147: while ((i < (s.len() as i64)) && (byte_at(s, i) != c)) {
                if (byte_at(s, i) == b'\\') {
                    i += 1;
                }
                i += 1;
            }
            i += 1;
            continue 'lp146;
        }
        'sw148: {
            match c {
                b'(' | b'[' | b'{' => {
                    depth += 1;
                }
                b')' | b']' | b'}' => {
                    depth -= 1;
                }
                _ => {
                    if ((depth == 0) && (slice_from(s, i)).starts_with("<<")) {
                        parts.push(slice_str(s, start, i));
                        i += 1;
                        start = (i + 1);
                    }
                }
            }
        }
        i += 1;
    }
    parts.push(slice_from(s, start));
    return parts.clone();
    Default::default()
}

// 📌 Ruby 部分集合
// 💡 rubyToUni は Ruby の部分集合を変換する（end ブロック形式）
#[allow(
    unused_mut,
    unused_parens,
    unused_labels,
    unreachable_code,
    unused_assignments
)]
pub fn ruby_to_uni(src: &str) -> Result<String, String> {
    // 💡 前処理でヘルパー定義を落とす前に生成コード検出を保持する
    let was_generated = detect_generated("ruby", src);
    // 💡 生成ヘルパー定義を読み飛ばし、instance_variable 形式を戻す
    let src_owned: String = {
        let mut kept: Vec<String> = Vec::new();
        let mut skip_depth = 0i64;
        for line in src.split('\n') {
            let trimmed = line.trim();
            if skip_depth == 0
                && (re_match(
                    r"^def\s+(uni_str|uni_print|uni_len|uni_add|uniCheckType|uni_type_parts|uni_actual_type|uni_type_name_compatible|uni_await)\b",
                    trimmed,
                ) || trimmed.starts_with("class UniTask"))
            {
                skip_depth = 1;
                continue;
            }
            if skip_depth > 0 {
                if re_match(
                    r"^(?:def|class|module|if|unless|case|begin|while|until|for)\b",
                    trimmed,
                ) || trimmed.contains(" do |")
                    || trimmed.ends_with(" do")
                {
                    skip_depth += 1;
                }
                if trimmed == "end" {
                    skip_depth -= 1;
                }
                continue;
            }
            kept.push(line.to_string());
        }
        let mut src2 = kept.join("\n");
        // 💡 async 本体の UniTask 外枠を外し、def へ印を付ける
        {
            let lines: Vec<String> = src2.split('\n').map(|x| x.to_string()).collect();
            let mut out: Vec<String> = Vec::new();
            let mut i = 0usize;
            while i < lines.len() {
                if i + 1 < lines.len()
                    && lines[i].trim().starts_with("def ")
                    && lines[i + 1].trim() == "return UniTask.new(-> {"
                {
                    out.push(format!("async {}", lines[i].trim()));
                    i += 1;
                    while i + 1 < lines.len() && lines[i + 1].trim() != "})" {
                        i += 1;
                        out.push(lines[i].clone());
                    }
                    i += 2;
                    continue;
                }
                out.push(lines[i].clone());
                i += 1;
            }
            src2 = out.join("\n");
        }
        src2 = replace_outside(&src2, r"\buni_str\(", "str(");
        src2 = replace_outside(&src2, r"\buni_await\(", "await (");
        src2 = re_replace_all(
            r"(?m)^(\s*)([A-Z]\w*)\.instance_variable_set\(:@(\w+),\s*(.+)\)$",
            &src2,
            "$1${2}_$3 = $4",
        );
        src2 = re_replace_all(
            r"([A-Z]\w*)\.instance_variable_get\(:@(\w+)\)",
            &src2,
            "${1}_$2",
        );
        src2 = re_replace_all(
            r"([\w\]]+)\.instance_variable_get\(:@(\w+)\)",
            &src2,
            "$1.$2",
        );
        src2 = re_replace_all(
            r"(?m)^(\s*)([\w\]]+)\.instance_variable_set\(:@(\w+),\s*(.+)\)$",
            &src2,
            "$1$2.$3 = $4",
        );
        src2
    };
    let src = src_owned.as_str();
    let mut c = new_rev_ctx("ruby", src);
    c.generated = c.generated || was_generated;
    for line in src.split('\n') {
        let m = re_captures(r"^([A-Z]\w*_\w+)\s*=", line.trim());
        if !m.is_empty() {
            c.static_vars.insert(m[1].clone(), true);
        }
    }
    let mut lines = rev_lines(src.to_string(), true);
    let mut stack: Vec<String> = Vec::new();
    // 💡 生成コードのヘルパー定義（uni_str 等・UniTask）を読み飛ばす深さ
    let mut skip_ruby: i64 = 0;
    'lp149: for (i, raw) in lines.clone().into_iter().enumerate() {
        let i = i as i64;
        let mut raw = raw;
        c.line_no = (i + 1);
        let mut content = trim_space(&(strip_line_comment(&raw.clone(), vec!["#".to_string()])));
        if (content.clone() == "") {
            continue 'lp149;
        }
        if skip_ruby > 0 {
            if content == "end" {
                skip_ruby -= 1;
            } else if re_match(
                r"^(?:def|class|module|if|unless|while|until|for|case|begin)\b",
                &content,
            ) || content.contains(" do |")
                || content.ends_with(" do")
            {
                skip_ruby += 1;
            }
            continue 'lp149;
        }
        if c.generated
            && (re_match(r"^def uni_(?:str|print|len|add|await)\b", &content)
                || content == "class UniTask")
        {
            skip_ruby = 1;
            continue 'lp149;
        }
        'lp150: for u in vec![
            "require".to_string(),
            "require_relative".to_string(),
            "include ".to_string(),
            "extend ".to_string(),
            "module ".to_string(),
            "lambda".to_string(),
            "proc".to_string(),
            "yield".to_string(),
            "attr_reader".to_string(),
            "attr_writer".to_string(),
            "private".to_string(),
            "protected".to_string(),
            "public".to_string(),
            "alias ".to_string(),
            "undef ".to_string(),
            "BEGIN".to_string(),
            "END".to_string(),
        ]
        .into_iter()
        {
            let mut u = u;
            if content.clone().starts_with(&u.clone()) {
                if matches!(
                    u.as_str(),
                    "attr_reader" | "attr_writer" | "private" | "protected" | "public"
                ) {
                    break 'lp150;
                }
                if matches!(u.as_str(), "require" | "require_relative") {
                    return Err(c.errf(format!(
                        "{} は未対応です（UniLangにモジュール機構がありません）: {}",
                        trim_space(&u),
                        content
                    )));
                }
                return Err(c.errf(format!("{} は未対応です", trim_space(&u.clone()))));
            }
        }
        if re_match(r"^(?:private|protected|public)\s*:", &content)
            || matches!(content.as_str(), "private" | "protected" | "public")
        {
            continue 'lp149;
        }
        if ((content.clone().starts_with("attr_accessor")
            || content.clone().starts_with("attr_reader"))
            || content.clone().starts_with("attr_writer"))
        {
            if let Some(sp) = content.find(' ') {
                for part in content[sp + 1..].split(',') {
                    let name = part.trim().trim_start_matches(':').trim().to_string();
                    if re_match(IDENT_RE, &name) && !c.class_stack.is_empty() {
                        let cls = c.class_stack.last().unwrap().name.clone();
                        let entry = c.class_fields.entry(cls).or_default();
                        if !entry.get(&name).copied().unwrap_or(false) {
                            entry.insert(name.clone(), true);
                            c.emit(&format!("let {}", name));
                        }
                    }
                }
            }
            continue 'lp149;
        }
        {
            let m = re_captures(
                r"^(\w+)\s*=\s*(.+)\.(map|select|filter)\s*\{\s*\|(\w+)\|\s*(.+)\}$",
                &content,
            );
            if !m.is_empty() {
                let recv = c.expr(m[2].trim().to_string())?;
                let body = c.expr(m[5].trim().to_string())?;
                c.declared.insert(m[4].clone(), true);
                if !c.declared.get(&m[1]).copied().unwrap_or(false) {
                    c.declared.insert(m[1].clone(), true);
                    c.emit(&format!("let {} = []", m[1]));
                } else {
                    c.emit(&format!("{} = []", m[1]));
                }
                c.open_block(format!("for {} in {} {{", m[4], recv), Some(String::new()));
                if m[3] == "map" {
                    c.emit(&format!("{} = push({}, {})", m[1], m[1], body));
                } else {
                    c.open_block(format!("if {} {{", body), None);
                    c.emit(&format!("{} = push({}, {})", m[1], m[1], m[4]));
                    c.close_block();
                }
                c.close_block();
                continue 'lp149;
            }
        }
        if (content.clone().contains(" do |") || content.clone().ends_with(" do")) {
            // 💡 xs.each do |x| 形式
            let mut m = re_captures("^(.+)\\.each\\s+do\\s*\\|(\\w+)\\|$", &content.clone());
            if !m.clone().is_empty() {
                let (mut iter, mut err) = split_result(c.expr(m.clone()[1_usize].clone()));
                if err.clone().is_some() {
                    return err.clone().map_or(Ok("".to_string()), Err);
                }
                c.declared.insert(m.clone()[2_usize].clone(), true);
                let mut inc = "".to_string();
                c.open_block(
                    (((("for ".to_string() + &(m.clone()[2_usize].clone())) + " in ")
                        + &iter.clone())
                        + " {"),
                    Some(inc.clone()),
                );
                stack.push("for".to_string());
                continue 'lp149;
            }
            return Err(c.errf(format!(
                "ブロック付きメソッド呼び出しは未対応です: {}",
                content.clone()
            )));
        }
        'sw151: {
            if (content.clone() == "end") {
                if ((stack.clone().len() as i64) == 0) {
                    return Err(c.errf("余分な end があります".to_string()));
                }
                if stack.last().map(|k| k.as_str()) == Some("when") {
                    stack.truncate(stack.len() - 1);
                    c.close_block();
                }
                if stack.last().map(|k| k.as_str()) == Some("def") && !c.out.is_empty() {
                    let last = c.out.last().unwrap().clone();
                    let trimmed = last.trim().to_string();
                    let indent_len = last.len() - last.trim_start_matches(' ').len();
                    if indent_len == (c.depth * 4) as usize
                        && trimmed != "}"
                        && !trimmed.starts_with("return")
                        && !trimmed.starts_with("print(")
                        && !trimmed.starts_with("let ")
                        && !trimmed.starts_with("if ")
                        && !trimmed.starts_with("for ")
                        && !trimmed.starts_with("while ")
                        && !trimmed.starts_with("throw")
                        && trimmed != "break"
                        && trimmed != "continue"
                        && !trimmed.contains(" = ")
                    {
                        let indent = " ".repeat(indent_len);
                        if let Some(l) = c.out.last_mut() {
                            *l = format!("{}return {}", indent, trimmed);
                        }
                    }
                }
                if stack.last().map(|k| k.as_str()) == Some("def") {
                    c.cur_fn = String::new();
                }
                stack.truncate(stack.len() - 1);
                c.close_block();
            } else if re_match("^class\\s+(\\w+)(?:\\s*<\\s*(\\w+))?$", &content.clone()) {
                let mut m = re_captures("^class\\s+(\\w+)(?:\\s*<\\s*(\\w+))?$", &content.clone());
                let mut header = ("class ".to_string() + &(m.clone()[1_usize].clone()));
                if (m.clone()[2_usize].clone() != "") {
                    header.push_str(&(" extends ".to_string() + &(m.clone()[2_usize].clone())));
                }
                c.class_stack.push(RevClass {
                    name: m.clone()[1_usize].clone(),
                    depth_before: c.depth,
                });
                c.emit(&(header.clone() + " {"));
                c.ruby_class_out_idx = c.out.len() - 1;
                c.depth += 1;
                stack.push("class".to_string());
            } else if re_match(
                r"^(async\s+)?def\s+(?:self\.)?(\w+)(?:\((.*)\))?$",
                &content,
            ) {
                let mut m =
                    re_captures(r"^(async\s+)?def\s+(self\.)?(\w+)(?:\((.*)\))?$", &content);
                let mut name = m[3].clone();
                if (name.clone() == "initialize") {
                    name = "init".to_string();
                }
                let (mut params, mut err) = split_result(c.parse_params_ruby(m[4].clone()));
                if err.clone().is_some() {
                    return err.clone().map_or(Ok("".to_string()), Err);
                }
                if ((c.class_stack.len() as i64) > 0) {
                    let mut cls = c.class_stack[((c.class_stack.len() as i64) - 1) as usize]
                        .clone()
                        .name
                        .clone();
                    if c.class_methods
                        .get(&(cls.clone()))
                        .cloned()
                        .unwrap_or_default()
                        .is_empty()
                    {
                        c.class_methods
                            .insert(cls.clone(), std::collections::HashMap::new());
                    }
                    c.class_methods
                        .entry(cls.clone())
                        .or_default()
                        .insert(name.clone(), true);
                }
                let mut prefix = if !m[1].is_empty() {
                    "async fn ".to_string()
                } else {
                    "fn ".to_string()
                };
                if !m[2].is_empty() && !c.class_stack.is_empty() {
                    prefix = format!("static {}", prefix);
                }
                let prefix = prefix.as_str();
                c.cur_fn = name.clone();
                c.open_block(
                    format!("{}{}({}) {{", prefix, name, params.join(", ")),
                    None,
                );
                stack.push("def".to_string());
            } else if content.clone().starts_with("def ") {
                return Err(c.errf(format!(
                    "メソッド定義の形式が未対応です: {}",
                    content.clone()
                )));
            } else if (re_match("^if\\s+(.+)$", &content.clone())
                && (!content.clone().contains(" then ")))
            {
                let mut cond = re_captures("^if\\s+(.+)$", &content.clone())[1_usize].clone();
                let (mut v, mut err) = split_result(c.expr(cond.clone()));
                if err.clone().is_some() {
                    return err.clone().map_or(Ok("".to_string()), Err);
                }
                c.open_block((("if ".to_string() + &v.clone()) + " {"), None);
                stack.push("if".to_string());
            } else if re_match("^unless\\s+(.+)$", &content.clone()) {
                let mut cond = re_captures("^unless\\s+(.+)$", &content.clone())[1_usize].clone();
                let (mut v, mut err) = split_result(c.expr(cond.clone()));
                if err.clone().is_some() {
                    return err.clone().map_or(Ok("".to_string()), Err);
                }
                c.open_block((("if !(".to_string() + &v.clone()) + ") {"), None);
                stack.push("if".to_string());
            } else if re_match("^elsif\\s+(.+)$", &content.clone()) {
                let mut cond = re_captures("^elsif\\s+(.+)$", &content.clone())[1_usize].clone();
                let (mut v, mut err) = split_result(c.expr(cond.clone()));
                if err.clone().is_some() {
                    return err.clone().map_or(Ok("".to_string()), Err);
                }
                c.depth -= 1;
                c.emit(&(("} else if ".to_string() + &v.clone()) + " {"));
                c.depth += 1;
            } else if (content.clone() == "else") {
                if matches!(
                    stack.last().map(|k| k.as_str()),
                    Some("when") | Some("case")
                ) {
                    if stack.last().map(|k| k.as_str()) == Some("when") {
                        c.depth -= 1;
                        c.emit("}");
                        stack.truncate(stack.len() - 1);
                    }
                    c.open_block("default {".to_string(), None);
                    stack.push("when".to_string());
                } else {
                    c.depth -= 1;
                    c.emit("} else {");
                    c.depth += 1;
                }
            } else if re_match("^while\\s+(.+)$", &content.clone()) {
                let mut cond = re_captures("^while\\s+(.+)$", &content.clone())[1_usize].clone();
                let (mut v, mut err) = split_result(c.expr(cond.clone()));
                if err.clone().is_some() {
                    return err.clone().map_or(Ok("".to_string()), Err);
                }
                let mut inc = "".to_string();
                c.open_block(
                    (("while ".to_string() + &v.clone()) + " {"),
                    Some(inc.clone()),
                );
                stack.push("while".to_string());
            } else if re_match("^until\\s+(.+)$", &content.clone()) {
                let mut cond = re_captures("^until\\s+(.+)$", &content.clone())[1_usize].clone();
                let (mut v, mut err) = split_result(c.expr(cond.clone()));
                if err.clone().is_some() {
                    return err.clone().map_or(Ok("".to_string()), Err);
                }
                let mut inc = "".to_string();
                c.open_block(
                    (("while !(".to_string() + &v.clone()) + ") {"),
                    Some(inc.clone()),
                );
                stack.push("while".to_string());
            } else if re_match("^for\\s+(\\w+)\\s+in\\s+(.+)$", &content.clone()) {
                let mut m = re_captures("^for\\s+(\\w+)\\s+in\\s+(.+)$", &content.clone());
                let mut iter = trim_space(&(m.clone()[2_usize].clone()));
                iter = trim_suffix(&iter.clone(), ".to_a");
                let mut iter_uni = String::new();
                let (mut r, mut ok, mut err) = split_result2(c.range_expr_ruby(iter.clone()));
                if err.clone().is_some() {
                    return err.clone().map_or(Ok("".to_string()), Err);
                } else if ok {
                    iter_uni = r.clone();
                } else {
                    let (mut v, mut err) = split_result(c.expr(iter.clone()));
                    if err.clone().is_some() {
                        return err.clone().map_or(Ok("".to_string()), Err);
                    }
                    iter_uni = v.clone();
                }
                c.declared.insert(m.clone()[1_usize].clone(), true);
                let mut inc = "".to_string();
                c.open_block(
                    (((("for ".to_string() + &(m.clone()[1_usize].clone())) + " in ")
                        + &iter_uni.clone())
                        + " {"),
                    Some(inc.clone()),
                );
                stack.push("for".to_string());
            } else if (content.clone() == "begin") {
                c.open_block("try {".to_string(), None);
                stack.push("begin".to_string());
            } else if content.clone().starts_with("rescue") {
                let mut m = re_captures(
                    "^rescue(?:\\s+[\\w:]+)?(?:\\s*=>\\s*(\\w+))?$",
                    &content.clone(),
                );
                if m.clone().is_empty() {
                    return Err(c.errf(format!("rescue の形式が未対応です: {}", content.clone())));
                }
                let mut var_name = m.clone()[1_usize].clone();
                if (var_name.clone() == "") {
                    var_name = "_e".to_string();
                }
                // 💡 生成形 rescue => _ex + 次行 e = _ex.message は呼び出し側で吸収する
                c.depth -= 1;
                c.emit(&(("} catch ".to_string() + &var_name.clone()) + " {"));
                c.depth += 1;
                c.declared.insert(var_name.clone(), true);
            } else if (content.clone() == "ensure") {
                c.depth -= 1;
                c.emit("} finally {");
                c.depth += 1;
            } else if let Some(after) = content.strip_prefix("case ") {
                let subj = after.trim().to_string();
                let v = c.expr(subj)?;
                c.open_block(format!("switch {} {{", v), None);
                stack.push("case".to_string());
            } else if let Some(after) = content.strip_prefix("when ") {
                let vals = after.trim().to_string();
                let mut out: Vec<String> = Vec::new();
                for part in split_top(&vals, b',') {
                    out.push(c.expr(part.trim().to_string())?);
                }
                if stack.last().map(|k| k.as_str()) == Some("when") {
                    c.depth -= 1;
                    c.emit("}");
                    stack.truncate(stack.len() - 1);
                }
                c.open_block(format!("case {} {{", out.join(", ")), None);
                stack.push("when".to_string());
            } else if content.clone().starts_with("raise") {
                let mut rest = trim_space(&(trim_prefix(&content.clone(), "raise")));
                if (rest.clone() == "") {
                    return Err(c.errf("再 raise は未対応です".to_string()));
                }
                let mut m = re_captures(
                    "^(?:Exception|RuntimeError|StandardError)\\s*,\\s*(.+)$",
                    &rest.clone(),
                );
                if !m.clone().is_empty() {
                    rest = m.clone()[1_usize].clone();
                } else {
                    let mut m = re_captures(
                        "^(?:Exception|RuntimeError|StandardError)(?:\\.new)?\\((.*)\\)$",
                        &rest.clone(),
                    );
                    if !m.clone().is_empty() {
                        rest = m.clone()[1_usize].clone();
                    }
                }
                let (mut v, mut err) = split_result(c.expr(rest.clone()));
                if err.clone().is_some() {
                    return err.clone().map_or(Ok("".to_string()), Err);
                }
                c.emit(&("throw ".to_string() + &v.clone()));
            } else {
                let mut err = split_unit(c.ruby_stmt(&content.clone(), &lines.clone(), i));
                if err.clone().is_some() {
                    return err.clone().map_or(Ok("".to_string()), Err);
                }
            }
        }
    }
    if (((stack.clone().len() as i64) > 0) || (c.depth != 0)) {
        return Err("ruby逆変換: end が不足しています".to_string());
    }
    return Ok((c.out).join("\n") + "\n");
    Ok(Default::default())
}

// 💡 parseParamsRuby は Ruby の引数列を読む
impl RevCtx {
    #[allow(
        unused_mut,
        unused_parens,
        unused_labels,
        unreachable_code,
        unused_assignments
    )]
    fn parse_params_ruby(&mut self, mut s: String) -> Result<Vec<String>, String> {
        s = trim_space(&s.clone());
        if (s.clone() == "") {
            return Ok(Vec::new());
        }
        let mut out: Vec<String> = Vec::new();
        'lp152: for p in split_top(&s.clone(), b',').into_iter() {
            let mut p = p;
            p = trim_space(&p.clone());
            if ((contains_any(&p.clone(), "*&") || p.clone().contains("="))
                || p.clone().contains(":"))
            {
                return Err(self.errf(format!(
                    "引数が未対応です（既定値・可変長・キーワード）: {}",
                    p.clone()
                )));
            }
            if (!re_match(IDENT_RE, &p.clone())) {
                return Err(self.errf(format!("引数が未対応です: {}", p.clone())));
            }
            out.push(p.clone());
            self.declared.insert(p.clone(), true);
        }
        return Ok(out.clone());
        Ok(Default::default())
    }
}

// 💡 rangeExprRuby は (0...n) / 0..n 形式を range() へ変換する
impl RevCtx {
    #[allow(
        unused_mut,
        unused_parens,
        unused_labels,
        unreachable_code,
        unused_assignments
    )]
    fn range_expr_ruby(&mut self, mut iter: String) -> Result<(String, bool), String> {
        iter = trim_space(&(unwrap_outer(iter.clone())));
        let mut m = re_captures("^0\\.\\.\\.(.+)$", &iter.clone());
        if !m.clone().is_empty() {
            let (mut v, mut err) = split_result(self.expr(m.clone()[1_usize].clone()));
            return err
                .clone()
                .map_or(Ok(((("range(".to_string() + &v.clone()) + ")"), true)), Err);
        }
        let mut m = re_captures("^0\\.\\.(\\d+)$", &iter.clone());
        if !m.clone().is_empty() {
            let (mut n, _) = split_result(atoi(&(m.clone()[1_usize].clone())));
            return Ok((format!("range({})", (n + 1)), true));
        }
        if iter.clone().contains("..") {
            return Err(self.errf(format!(
                "0 始まり以外の範囲式は未対応です: {}",
                iter.clone()
            )));
        }
        return Ok(("".to_string(), false));
        Ok(Default::default())
    }
}

// 💡 rubyStmt は Ruby の単文を処理する
impl RevCtx {
    #[allow(
        unused_mut,
        unused_parens,
        unused_labels,
        unreachable_code,
        unused_assignments
    )]
    #[allow(clippy::only_used_in_recursion)]
    fn ruby_stmt(&mut self, content: &str, lines: &[String], mut idx: i64) -> Result<(), String> {
        let mut s = content.to_string();
        if !self.class_stack.is_empty() {
            let m = re_captures(r"^(_uni_\w+)\((.*)\)$", &s);
            if !m.is_empty() {
                s = format!("this.{}({})", m[1], m[2]);
            }
        }
        // 💡 生成形 e = _ex.message は catch 変数へ吸収済みとして落とす
        let mut m = re_captures("^(\\w+)\\s*=\\s*_ex\\.message$", &s.clone());
        if !m.clone().is_empty() {
            // 💡 直前の catch _ex を catch e へ書き換える
            let mut j = ((self.out.len() as i64) - 1);
            'lp153: loop {
                if !(j >= 0) {
                    break;
                }
                if (self.out[(j) as usize].clone()).contains("catch _ex") {
                    let __t1 = (j) as usize;
                    self.out[__t1] = replace_n_str(
                        &(self.out[(j) as usize].clone()),
                        "catch _ex",
                        &("catch ".to_string() + &(m.clone()[1_usize].clone())),
                        1,
                    );
                    self.declared.insert(m.clone()[1_usize].clone(), true);
                    return Ok(());
                }
                j -= 1;
            }
            return Ok(());
        }
        // 💡 修飾子 if/unless
        let mut m = re_captures("^(.+?)\\s+(if|unless)\\s+(.+)$", &s.clone());
        if (!m.clone().is_empty() && (!(m.clone()[1_usize].clone()).contains("="))) {
            let (mut cond, mut err) = split_result(self.expr(m.clone()[3_usize].clone()));
            if err.clone().is_some() {
                return err.clone().map_or(Ok(()), Err);
            }
            if (m.clone()[2_usize].clone() == "unless") {
                cond = (("!(".to_string() + &cond.clone()) + ")");
            }
            self.open_block((("if ".to_string() + &cond.clone()) + " {"), None);
            let mut err = split_unit(self.ruby_stmt(&(m.clone()[1_usize].clone()), lines, idx));
            if err.clone().is_some() {
                return err.clone().map_or(Ok(()), Err);
            }
            self.close_block();
            return Ok(());
        }
        // 💡 puts / print / p
        let mut m = re_captures("^(?:puts|print|p)\\s+(.+)$", &s.clone());
        if (!m.clone().is_empty()
            && (!(trim_space(&(m.clone()[1_usize].clone()))).starts_with("=")))
        {
            let (mut v, mut err) = split_result(self.expr(m.clone()[1_usize].clone()));
            if err.clone().is_some() {
                return err.clone().map_or(Ok(()), Err);
            }
            self.emit(&(("print(".to_string() + &v.clone()) + ")"));
            return Ok(());
        }
        if ((s.clone() == "puts") || (s.clone() == "print")) {
            self.emit("print(\"\")");
            return Ok(());
        }
        // 💡 return / break / continue / next
        if ((s.clone() == "return") || s.clone().starts_with("return ")) {
            let mut rest = trim_space(&(trim_prefix(&s.clone(), "return")));
            if (rest.clone() == "") {
                self.emit("return null");
                return Ok(());
            }
            let (mut v, mut err) = split_result(self.expr(rest.clone()));
            if err.clone().is_some() {
                return err.clone().map_or(Ok(()), Err);
            }
            self.emit(&("return ".to_string() + &v.clone()));
            return Ok(());
        }
        if (s.clone() == "break") {
            self.emit("break");
            return Ok(());
        }
        if ((s.clone() == "next") || (s.clone() == "continue")) {
            self.emit("continue");
            return Ok(());
        }
        // 💡 複合代入
        let mut m = re_captures(COMPOUND_ASSIGN_RE, &s.clone());
        if (!m.clone().is_empty() && self.valid_target_ruby(m.clone()[1_usize].clone())) {
            let (mut t, mut err) = split_result(self.expr(m.clone()[1_usize].clone()));
            if err.clone().is_some() {
                return err.clone().map_or(Ok(()), Err);
            }
            let (mut v, mut err) = split_result(self.expr(m.clone()[3_usize].clone()));
            if err.clone().is_some() {
                return err.clone().map_or(Ok(()), Err);
            }
            self.emit(
                &(((((((t.clone() + " = ") + &t.clone()) + " ") + &(m.clone()[2_usize].clone()))
                    + " (")
                    + &v.clone())
                    + ")"),
            );
            return Ok(());
        }
        // 💡 代入（初出は let）
        let mut m = re_captures(PLAIN_ASSIGN_RE, &s.clone());
        if (!m.clone().is_empty() && self.valid_target_ruby(m.clone()[1_usize].clone())) {
            let mut t_raw = trim_space(&(m.clone()[1_usize].clone()));
            let (mut t, mut err) = split_result(self.expr(t_raw.clone()));
            if err.clone().is_some() {
                return err.clone().map_or(Ok(()), Err);
            }
            let (mut v, mut err) = split_result(self.expr(m.clone()[2_usize].clone()));
            if err.clone().is_some() {
                return err.clone().map_or(Ok(()), Err);
            }
            if self.cur_fn == "init" && v == "null" && !self.class_stack.is_empty() {
                let m = re_captures(r"^this\.(\w+)$", &t);
                if !m.is_empty() {
                    let cls = self.class_stack.last().unwrap().name.clone();
                    let entry = self.class_fields.entry(cls).or_default();
                    if !entry.get(&m[1]).copied().unwrap_or(false) {
                        entry.insert(m[1].clone(), true);
                        let out_idx = self.ruby_class_out_idx;
                        let cnt = *self.ruby_inserted.get(&out_idx).unwrap_or(&0);
                        self.ruby_inserted.insert(out_idx, cnt + 1);
                        let pos = out_idx + 1 + cnt;
                        let line = format!(
                            "{}let {}",
                            "    ".repeat((self.depth - 1).max(0) as usize),
                            m[1]
                        );
                        self.out.insert(pos, line);
                    }
                    return Ok(());
                }
            }
            if re_match(IDENT_RE, &t)
                && self.static_vars.get(&t).copied().unwrap_or(false)
                && self.depth == 0
                && !self.static_var_emitted.get(&t).copied().unwrap_or(false)
            {
                self.static_var_emitted.insert(t.clone(), true);
                self.declared.insert(t.clone(), true);
                self.track_var_class(&t.clone(), v.clone());
                self.emit(&format!("let {} = {}", t, v));
                return Ok(());
            }
            if (re_match(IDENT_RE, &t.clone())
                && (!self.declared.get(&(t.clone())).copied().unwrap_or(false))
                && (!self.static_vars.get(&(t.clone())).copied().unwrap_or(false)))
            {
                self.declared.insert(t.clone(), true);
                self.track_var_class(&t.clone(), v.clone());
                self.emit(&((("let ".to_string() + &t.clone()) + " = ") + &v.clone()));
                return Ok(());
            }
            if re_match(IDENT_RE, &t.clone()) {
                self.track_var_class(&t.clone(), v.clone());
            }
            self.emit(&((t.clone() + " = ") + &v.clone()));
            return Ok(());
        }
        // 💡 push 系
        let mut m = re_captures(PUSH_STMT_RE, &s.clone());
        if !m.clone().is_empty() {
            let (mut recv, mut err) = split_result(self.expr(m.clone()[1_usize].clone()));
            if err.clone().is_some() {
                return err.clone().map_or(Ok(()), Err);
            }
            let (mut arg, mut err) = split_result(self.expr(m.clone()[3_usize].clone()));
            if err.clone().is_some() {
                return err.clone().map_or(Ok(()), Err);
            }
            self.emit(
                &(((((recv.clone() + " = push(") + &recv.clone()) + ", ") + &arg.clone()) + ")"),
            );
            return Ok(());
        }
        // 💡 式文
        let (mut v, mut err) = split_result(self.expr(s.clone()));
        if err.clone().is_some() {
            return err.clone().map_or(Ok(()), Err);
        }
        self.emit(&v.clone());
        return Ok(());
        Ok(())
    }
}

// 💡 validTargetRuby は Ruby の代入先として妥当か調べる
impl RevCtx {
    #[allow(
        unused_mut,
        unused_parens,
        unused_labels,
        unreachable_code,
        unused_assignments
    )]
    fn valid_target_ruby(&mut self, mut t: String) -> bool {
        t = trim_space(&t.clone());
        if (t.clone().starts_with("@@") || t.clone().starts_with("$")) {
            return false;
        }
        t = re_replace_all("@(\\w+)", &t.clone(), "this.$1");
        return re_match(TARGET_RE, &t.clone());
        Default::default()
    }
}

// 📌 各言語の入口
pub fn typescript_to_uni(src: &str) -> Result<String, String> {
    brace_to_uni("typescript", src)
}
pub fn php_to_uni(src: &str) -> Result<String, String> {
    brace_to_uni("php", src)
}
pub fn rust_to_uni(src: &str) -> Result<String, String> {
    brace_to_uni("rust", src)
}
pub fn java_to_uni(src: &str) -> Result<String, String> {
    brace_to_uni("java", src)
}
pub fn csharp_to_uni(src: &str) -> Result<String, String> {
    brace_to_uni("csharp", src)
}
pub fn kotlin_to_uni(src: &str) -> Result<String, String> {
    brace_to_uni("kotlin", src)
}
pub fn swift_to_uni(src: &str) -> Result<String, String> {
    brace_to_uni("swift", src)
}
pub fn c_to_uni(src: &str) -> Result<String, String> {
    brace_to_uni("c", src)
}
pub fn cpp_to_uni(src: &str) -> Result<String, String> {
    brace_to_uni("cpp", src)
}
