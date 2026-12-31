// 📌 生成先言語の予約語と衝突する識別子のリネーム（Go版 reserved.go と同範囲）
use crate::ast::{Node, Program};
use std::collections::{HashMap, HashSet};
use std::rc::Rc;

// 💡 reserved_idents はターゲット言語で変数・関数・クラス名に使えない語
fn reserved_idents(target: &str) -> &'static [&'static str] {
    match target {
        "python" => &[
            "False", "None", "True", "and", "as", "assert", "async", "await", "break", "class",
            "continue", "def", "del", "elif", "else", "except", "finally", "for", "from", "global",
            "if", "import", "in", "is", "lambda", "nonlocal", "not", "or", "pass", "raise",
            "return", "try", "while", "with", "yield",
        ],
        "javascript" => &[
            "abstract",
            "arguments",
            "await",
            "boolean",
            "break",
            "byte",
            "case",
            "catch",
            "char",
            "class",
            "const",
            "continue",
            "debugger",
            "default",
            "delete",
            "do",
            "double",
            "else",
            "enum",
            "eval",
            "export",
            "extends",
            "false",
            "final",
            "finally",
            "float",
            "for",
            "function",
            "goto",
            "if",
            "implements",
            "import",
            "in",
            "instanceof",
            "int",
            "interface",
            "let",
            "long",
            "native",
            "new",
            "null",
            "package",
            "private",
            "protected",
            "public",
            "return",
            "short",
            "static",
            "super",
            "switch",
            "synchronized",
            "this",
            "throw",
            "transient",
            "true",
            "try",
            "typeof",
            "var",
            "void",
            "volatile",
            "while",
            "with",
            "yield",
        ],
        "typescript" => &[
            "abstract",
            "arguments",
            "await",
            "boolean",
            "break",
            "byte",
            "case",
            "catch",
            "char",
            "class",
            "const",
            "continue",
            "debugger",
            "default",
            "delete",
            "do",
            "double",
            "else",
            "enum",
            "eval",
            "export",
            "extends",
            "false",
            "final",
            "finally",
            "float",
            "for",
            "function",
            "goto",
            "if",
            "implements",
            "import",
            "in",
            "instanceof",
            "int",
            "interface",
            "let",
            "long",
            "native",
            "new",
            "null",
            "package",
            "private",
            "protected",
            "public",
            "return",
            "short",
            "static",
            "super",
            "switch",
            "synchronized",
            "this",
            "throw",
            "transient",
            "true",
            "try",
            "typeof",
            "var",
            "void",
            "volatile",
            "while",
            "with",
            "yield",
        ],
        "go" => &[
            "break",
            "case",
            "chan",
            "const",
            "continue",
            "default",
            "defer",
            "else",
            "fallthrough",
            "for",
            "func",
            "go",
            "goto",
            "if",
            "import",
            "interface",
            "main",
            "map",
            "package",
            "range",
            "return",
            "select",
            "struct",
            "switch",
            "type",
            "var",
        ],
        "ruby" => &[
            "BEGIN", "END", "alias", "and", "begin", "break", "case", "class", "def", "defined",
            "do", "else", "elsif", "end", "ensure", "false", "for", "if", "in", "module", "next",
            "nil", "not", "or", "redo", "rescue", "retry", "return", "self", "super", "then",
            "true", "undef", "unless", "until", "when", "while", "yield",
        ],
        "php" => &[
            "abstract",
            "and",
            "array",
            "as",
            "break",
            "callable",
            "case",
            "catch",
            "class",
            "clone",
            "const",
            "continue",
            "declare",
            "default",
            "do",
            "echo",
            "else",
            "elseif",
            "empty",
            "enddeclare",
            "endfor",
            "endforeach",
            "endif",
            "endswitch",
            "endwhile",
            "extends",
            "final",
            "finally",
            "fn",
            "for",
            "foreach",
            "function",
            "global",
            "goto",
            "if",
            "implements",
            "include",
            "include_once",
            "instanceof",
            "insteadof",
            "interface",
            "isset",
            "list",
            "match",
            "namespace",
            "new",
            "or",
            "print",
            "private",
            "protected",
            "public",
            "require",
            "require_once",
            "return",
            "static",
            "switch",
            "throw",
            "trait",
            "try",
            "unset",
            "use",
            "var",
            "while",
            "xor",
            "yield",
            "yield_from",
            "int",
            "float",
            "bool",
            "string",
            "true",
            "false",
            "null",
            "void",
            "iterable",
            "object",
            "mixed",
            "parent",
            "self",
        ],
        "rust" => &[
            "abstract", "as", "async", "await", "become", "box", "break", "const", "continue",
            "crate", "do", "dyn", "else", "enum", "extern", "false", "final", "fn", "for", "gen",
            "if", "impl", "in", "let", "loop", "macro", "main", "match", "mod", "move", "mut",
            "override", "priv", "pub", "ref", "return", "self", "Self", "static", "struct",
            "super", "trait", "true", "try", "type", "typeof", "union", "unsafe", "unsized", "use",
            "virtual", "where", "while", "yield",
        ],
        "java" => &[
            "abstract",
            "assert",
            "boolean",
            "break",
            "byte",
            "case",
            "catch",
            "char",
            "class",
            "const",
            "continue",
            "default",
            "do",
            "double",
            "else",
            "enum",
            "extends",
            "final",
            "finally",
            "float",
            "for",
            "goto",
            "if",
            "implements",
            "import",
            "instanceof",
            "int",
            "interface",
            "long",
            "main",
            "native",
            "new",
            "package",
            "permits",
            "private",
            "protected",
            "public",
            "record",
            "return",
            "sealed",
            "short",
            "static",
            "strictfp",
            "super",
            "switch",
            "synchronized",
            "this",
            "throw",
            "throws",
            "transient",
            "try",
            "var",
            "void",
            "volatile",
            "while",
            "yield",
            "true",
            "false",
            "null",
        ],
        "csharp" => &[
            "abstract",
            "as",
            "base",
            "bool",
            "break",
            "byte",
            "case",
            "catch",
            "char",
            "checked",
            "class",
            "const",
            "continue",
            "decimal",
            "default",
            "delegate",
            "do",
            "double",
            "else",
            "enum",
            "event",
            "explicit",
            "extern",
            "false",
            "finally",
            "fixed",
            "float",
            "for",
            "foreach",
            "goto",
            "if",
            "implicit",
            "in",
            "int",
            "interface",
            "internal",
            "is",
            "lock",
            "long",
            "Main",
            "namespace",
            "new",
            "null",
            "object",
            "operator",
            "out",
            "override",
            "params",
            "private",
            "protected",
            "public",
            "readonly",
            "ref",
            "return",
            "sbyte",
            "sealed",
            "short",
            "sizeof",
            "stackalloc",
            "static",
            "string",
            "struct",
            "switch",
            "this",
            "throw",
            "true",
            "try",
            "typeof",
            "uint",
            "ulong",
            "unchecked",
            "unsafe",
            "ushort",
            "using",
            "virtual",
            "void",
            "volatile",
            "while",
        ],
        "kotlin" => &[
            "as",
            "break",
            "class",
            "continue",
            "do",
            "else",
            "false",
            "for",
            "fun",
            "if",
            "in",
            "interface",
            "is",
            "main",
            "null",
            "object",
            "package",
            "return",
            "super",
            "this",
            "throw",
            "true",
            "try",
            "typealias",
            "typeof",
            "val",
            "var",
            "when",
            "while",
        ],
        "swift" => &[
            "Any",
            "Self",
            "actor",
            "as",
            "associatedtype",
            "break",
            "case",
            "catch",
            "class",
            "continue",
            "default",
            "defer",
            "deinit",
            "do",
            "else",
            "enum",
            "extension",
            "fallthrough",
            "false",
            "fileprivate",
            "for",
            "func",
            "guard",
            "if",
            "import",
            "in",
            "init",
            "inout",
            "internal",
            "is",
            "let",
            "nil",
            "open",
            "operator",
            "precedencegroup",
            "private",
            "protocol",
            "public",
            "repeat",
            "rethrows",
            "return",
            "self",
            "static",
            "struct",
            "subscript",
            "super",
            "switch",
            "throw",
            "throws",
            "true",
            "try",
            "typealias",
            "var",
            "where",
            "while",
        ],
        "c" => &[
            "_Atomic",
            "_Bool",
            "_Complex",
            "_Generic",
            "_Imaginary",
            "_Noreturn",
            "_Static_assert",
            "_Thread_local",
            "auto",
            "break",
            "case",
            "char",
            "const",
            "continue",
            "default",
            "do",
            "double",
            "else",
            "enum",
            "extern",
            "float",
            "for",
            "goto",
            "if",
            "inline",
            "int",
            "long",
            "main",
            "register",
            "restrict",
            "return",
            "short",
            "signed",
            "sizeof",
            "static",
            "struct",
            "switch",
            "typedef",
            "union",
            "unsigned",
            "void",
            "volatile",
            "while",
        ],
        "cpp" => &[
            "_Atomic",
            "_Bool",
            "_Complex",
            "_Generic",
            "_Imaginary",
            "_Noreturn",
            "_Static_assert",
            "_Thread_local",
            "alignas",
            "alignof",
            "and",
            "and_eq",
            "asm",
            "atomic_cancel",
            "atomic_commit",
            "atomic_noexcept",
            "auto",
            "bitand",
            "bitor",
            "bool",
            "break",
            "case",
            "catch",
            "char",
            "char16_t",
            "char32_t",
            "char8_t",
            "class",
            "compl",
            "concept",
            "const",
            "const_cast",
            "consteval",
            "constexpr",
            "constinit",
            "continue",
            "co_await",
            "co_return",
            "co_yield",
            "decltype",
            "default",
            "delete",
            "do",
            "double",
            "dynamic_cast",
            "else",
            "enum",
            "explicit",
            "export",
            "extern",
            "false",
            "final",
            "float",
            "for",
            "friend",
            "goto",
            "if",
            "import",
            "inline",
            "int",
            "long",
            "main",
            "module",
            "mutable",
            "namespace",
            "new",
            "noexcept",
            "not",
            "not_eq",
            "nullptr",
            "operator",
            "or",
            "or_eq",
            "override",
            "private",
            "protected",
            "public",
            "reflexpr",
            "register",
            "reinterpret_cast",
            "requires",
            "restrict",
            "return",
            "short",
            "signed",
            "sizeof",
            "static",
            "static_assert",
            "static_cast",
            "struct",
            "switch",
            "synchronized",
            "template",
            "this",
            "thread_local",
            "throw",
            "true",
            "try",
            "type",
            "typedef",
            "typeid",
            "typename",
            "union",
            "unsigned",
            "using",
            "virtual",
            "void",
            "volatile",
            "wchar_t",
            "while",
            "xor",
            "xor_eq",
        ],
        _ => &[],
    }
}

// 💡 builtin_names は組み込み呼び出し名（生成側が名前で判定するため改名しない）
fn is_builtin(name: &str) -> bool {
    matches!(name, "print" | "len" | "range" | "str" | "int" | "push")
}

struct Renamer {
    reserved: HashSet<String>,
    used: HashSet<String>,
    declared_types: HashSet<String>,
    rename: HashMap<String, String>,
}

impl Renamer {
    fn name(&mut self, s: &str) -> String {
        if s.is_empty() || !self.reserved.contains(s) || s == "this" || s == "super" {
            return s.to_string();
        }
        if let Some(r) = self.rename.get(s) {
            return r.clone();
        }
        let mut r = format!("{}_uni", s);
        while self.used.contains(&r) || self.reserved.contains(&r) {
            r.push_str("_uni");
        }
        self.used.insert(r.clone());
        self.rename.insert(s.to_string(), r.clone());
        r
    }
    // 💡 type_name は型注釈内の宣言済みクラス名・型パラメータ名だけ改名する
    fn type_name(&mut self, s: &str) -> String {
        if s.is_empty() {
            return String::new();
        }
        let mut out = String::new();
        let mut start: Option<usize> = None;
        for (i, c) in s.char_indices() {
            if c == '_' || c.is_ascii_alphanumeric() {
                if start.is_none() {
                    start = Some(i);
                }
            } else {
                if let Some(st) = start.take() {
                    let tok = &s[st..i];
                    if self.declared_types.contains(tok) {
                        out.push_str(&self.name(tok));
                    } else {
                        out.push_str(tok);
                    }
                }
                out.push(c);
            }
        }
        if let Some(st) = start {
            let tok = &s[st..];
            if self.declared_types.contains(tok) {
                out.push_str(&self.name(tok));
            } else {
                out.push_str(tok);
            }
        }
        out
    }
    fn collect_all(&mut self, stmts: &[Node]) {
        for s in stmts {
            self.collect(s);
        }
    }
    fn collect(&mut self, n: &Node) {
        match n {
            Node::Let { name, val, .. } => {
                self.used.insert(name.clone());
                self.collect(val);
            }
            Node::Assign { target, val } => {
                self.collect(target);
                self.collect(val);
            }
            Node::ExprStmt { val } => self.collect(val),
            Node::If { cond, then, else_ } => {
                self.collect(cond);
                self.collect_all(then);
                self.collect_all(else_);
            }
            Node::While { cond, body } => {
                self.collect(cond);
                self.collect_all(body);
            }
            Node::For { var, iter, body } => {
                self.used.insert(var.clone());
                self.collect(iter);
                self.collect_all(body);
            }
            Node::Fn(f) => {
                self.used.insert(f.name.clone());
                for p in &f.params {
                    self.used.insert(p.clone());
                }
                for tp in &f.type_params {
                    self.used.insert(tp.clone());
                    self.declared_types.insert(tp.clone());
                }
                self.collect_all(&f.body);
            }
            Node::Class(c) => {
                self.used.insert(c.name.clone());
                self.declared_types.insert(c.name.clone());
                for tp in &c.type_params {
                    self.used.insert(tp.clone());
                    self.declared_types.insert(tp.clone());
                }
                for f in &c.fields {
                    if let Some(v) = &f.val {
                        self.collect(v);
                    }
                }
                for f in &c.static_fields {
                    if let Some(v) = &f.val {
                        self.collect(v);
                    }
                }
                for m in &c.methods {
                    self.collect(&Node::Fn(m.clone()));
                }
            }
            Node::Return { val } => {
                if let Some(v) = val {
                    self.collect(v);
                }
            }
            Node::Throw(v) => self.collect(v),
            Node::Try {
                body,
                catch_var,
                catch,
                finally,
                ..
            } => {
                self.used.insert(catch_var.clone());
                self.collect_all(body);
                self.collect_all(catch);
                self.collect_all(finally);
            }
            Node::Ident(name) => {
                self.used.insert(name.clone());
            }
            Node::List(elems) => {
                for e in elems {
                    self.collect(e);
                }
            }
            Node::Dict { vals, .. } => {
                for v in vals {
                    self.collect(v);
                }
            }
            Node::Index { obj, idx } => {
                self.collect(obj);
                self.collect(idx);
            }
            Node::Call { name, args, .. } => {
                self.used.insert(name.clone());
                for a in args {
                    self.collect(a);
                }
            }
            Node::Binary { l, r, .. } => {
                self.collect(l);
                self.collect(r);
            }
            Node::Member { obj, .. } => self.collect(obj),
            Node::MethodCall { obj, args, .. } => {
                self.collect(obj);
                for a in args {
                    self.collect(a);
                }
            }
            Node::Await(v) => self.collect(v),
            Node::Unary { v, .. } => self.collect(v),
            _ => {}
        }
    }
    fn walk_all(&mut self, stmts: &mut [Node]) {
        for s in stmts {
            self.walk(s);
        }
    }
    fn walk_fn(&mut self, f: &mut crate::ast::FnDecl, rename_name: bool) {
        if rename_name {
            f.name = self.name(&f.name.clone());
        }
        for i in 0..f.params.len() {
            f.params[i] = self.name(&f.params[i].clone());
        }
        for i in 0..f.type_params.len() {
            f.type_params[i] = self.name(&f.type_params[i].clone());
        }
        for i in 0..f.param_types.len() {
            f.param_types[i] = self.type_name(&f.param_types[i].clone());
        }
        f.return_type = self.type_name(&f.return_type.clone());
        // 💡 定義クラス名も改名に追随させる（private 解決の参照先）
        f.defining_class = self.name(&f.defining_class.clone());
        self.walk_all(&mut f.body);
    }
    fn walk(&mut self, n: &mut Node) {
        match n {
            Node::Let {
                name, val, type_, ..
            } => {
                *name = self.name(&name.clone());
                *type_ = self.type_name(&type_.clone());
                self.walk(val);
            }
            Node::Assign { target, val } => {
                self.walk(target);
                self.walk(val);
            }
            Node::ExprStmt { val } => self.walk(val),
            Node::If { cond, then, else_ } => {
                self.walk(cond);
                self.walk_all(then);
                self.walk_all(else_);
            }
            Node::While { cond, body } => {
                self.walk(cond);
                self.walk_all(body);
            }
            Node::For { var, iter, body } => {
                *var = self.name(&var.clone());
                self.walk(iter);
                self.walk_all(body);
            }
            Node::Fn(f) => {
                let f = Rc::make_mut(f);
                self.walk_fn(f, true);
            }
            Node::Class(c) => {
                let c = Rc::make_mut(c);
                c.name = self.name(&c.name.clone());
                c.parent = self.name(&c.parent.clone());
                for i in 0..c.parents.len() {
                    c.parents[i] = self.name(&c.parents[i].clone());
                }
                for i in 0..c.type_params.len() {
                    c.type_params[i] = self.name(&c.type_params[i].clone());
                }
                for args in c.parent_type_args.iter_mut() {
                    for a in args.iter_mut() {
                        *a = self.type_name(&a.clone());
                    }
                }
                for f in c.fields.iter_mut() {
                    let f = Rc::make_mut(f);
                    f.type_ = self.type_name(&f.type_.clone());
                    if let Some(v) = &mut f.val {
                        self.walk(v);
                    }
                }
                for f in c.static_fields.iter_mut() {
                    let f = Rc::make_mut(f);
                    f.type_ = self.type_name(&f.type_.clone());
                    if let Some(v) = &mut f.val {
                        self.walk(v);
                    }
                }
                for m in c.methods.iter_mut() {
                    // 💡 メソッド名は属性・ディスパッチ文字列として出すため改名しない
                    let m = Rc::make_mut(m);
                    self.walk_fn(m, false);
                }
            }
            Node::Return { val } => {
                if let Some(v) = val {
                    self.walk(v);
                }
            }
            Node::Throw(v) => self.walk(v),
            Node::Try {
                body,
                catch_var,
                catch,
                finally,
                ..
            } => {
                *catch_var = self.name(&catch_var.clone());
                self.walk_all(body);
                self.walk_all(catch);
                self.walk_all(finally);
            }
            Node::Ident(name) => {
                *name = self.name(&name.clone());
            }
            Node::List(elems) => {
                for e in elems {
                    self.walk(e);
                }
            }
            Node::Dict { vals, .. } => {
                for v in vals {
                    self.walk(v);
                }
            }
            Node::Index { obj, idx } => {
                self.walk(obj);
                self.walk(idx);
            }
            Node::Call {
                name,
                args,
                type_args,
            } => {
                if !is_builtin(name) {
                    *name = self.name(&name.clone());
                }
                for a in type_args.iter_mut() {
                    *a = self.type_name(&a.clone());
                }
                for a in args {
                    self.walk(a);
                }
            }
            Node::Binary { l, r, .. } => {
                self.walk(l);
                self.walk(r);
            }
            Node::Member { obj, .. } => self.walk(obj),
            Node::MethodCall {
                obj,
                args,
                type_args,
                ..
            } => {
                self.walk(obj);
                for a in type_args.iter_mut() {
                    *a = self.type_name(&a.clone());
                }
                for a in args {
                    self.walk(a);
                }
            }
            Node::Await(v) => self.walk(v),
            Node::Unary { v, .. } => self.walk(v),
            _ => {}
        }
    }
}

// 💡 rename_reserved_idents は複製済みプログラム内の予約語識別子を
// name_uni へ一貫して改名する。メソッド名・フィールド名・辞書キーは対象外。
pub fn rename_reserved_idents(prog: &mut Program, target: &str) {
    let reserved: HashSet<String> = reserved_idents(target)
        .iter()
        .map(|s| s.to_string())
        .collect();
    if reserved.is_empty() {
        return;
    }
    let mut r = Renamer {
        reserved,
        used: HashSet::new(),
        declared_types: HashSet::new(),
        rename: HashMap::new(),
    };
    r.collect_all(&prog.stmts);
    r.walk_all(&mut prog.stmts);
}
