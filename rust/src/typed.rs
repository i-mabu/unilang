// 📌 静的型付けターゲット（Rust/Java/C#）生成
use crate::ast::{ClassDecl, FnDecl, Node, Program};
use crate::lower;
use std::collections::HashSet;
use std::rc::Rc;

// 💡 生成状態（対象・出力・字下げ・非同期有無）
struct TypedGen {
    target: String,
    sb: String,
    indent: usize,
    temp: usize,
    async_: bool,
    // 💡 globals は静的フィールド lowering 先の変数名集合（Rust thread_local 用）
    globals: HashSet<String>,
}

impl TypedGen {
    // 💡 現在の字下げで1行出力する
    fn line(&mut self, s: &str) {
        self.sb.push_str(&"    ".repeat(self.indent));
        self.sb.push_str(s);
        self.sb.push('\n');
    }

    // 💡 Go版の semi に対応（現行生成では未使用）
    #[allow(dead_code)]
    fn semi(&self) -> &str {
        ";"
    }
}

// 💡 Go版 generateTyped に対応する入口
pub fn generate_typed(
    prog: &Program,
    target: &str,
    _info: Option<&crate::genruntime::TypedInfo>,
) -> Result<String, String> {
    let classes = lower::effective_classes(prog);
    let async_ = lower::has_async(prog);
    let prog = lower::lower_classes(prog);
    let mut g = TypedGen {
        target: target.to_string(),
        sb: String::new(),
        indent: 0,
        temp: 0,
        async_,
        globals: HashSet::new(),
    };
    match target {
        "rust" => {
            g.sb.push_str(RUST_PRELUDE);
            g.sb.push_str(crate::checkhelpers::RUST_CHECK_HELPER);
            if async_ {
                g.sb.push_str(RUST_ASYNC_PRELUDE);
            }
        }
        "java" => {
            g.sb.push_str(JAVA_PRELUDE_HEAD);
            g.sb.push_str(crate::checkhelpers::JAVA_CHECK_HELPER);
            if async_ {
                g.sb.push_str(JAVA_ASYNC_PRELUDE);
            }
        }
        "csharp" => {
            g.sb.push_str(CSHARP_PRELUDE_HEAD);
            g.sb.push_str(crate::checkhelpers::CSHARP_CHECK_HELPER);
            if async_ {
                g.sb.push_str(CSHARP_ASYNC_PRELUDE);
            }
        }
        _ => {}
    }
    for s in &prog.stmts {
        if let Node::Let {
            name, global: true, ..
        } = s
        {
            g.globals.insert(name.clone());
            if target == "rust" {
                // 💡 Rust の静的フィールドは thread_local へ置く（V は Rc を含み
                // Sync でないため static にはできない）。初期化は main 内の
                // クラス定義位置で行い、実行順とトップレベル変数参照を保つ。
                g.line(&format!(
                    "thread_local! {{ static UNI_STATIC_{}: std::cell::RefCell<V> = std::cell::RefCell::new(V::Null); }}",
                    name
                ));
            }
        }
    }
    let mut fns: Vec<Rc<FnDecl>> = Vec::new();
    for s in &prog.stmts {
        if let Node::Fn(f) = s {
            fns.push(f.clone());
        }
    }
    for f in &fns {
        g.fn_(f)?;
    }
    if !classes.is_empty() {
        g.dispatch(&classes);
    }
    if target != "rust" {
        for s in &prog.stmts {
            if let Node::Let { global: true, .. } = s {
                g.stmt(s)?;
            }
        }
    }
    match target {
        "rust" => {
            g.line("fn main() {");
            g.line("    std::panic::set_hook(Box::new(|_| {}));");
        }
        "java" => {
            g.line("public static void main(String[] args) {");
        }
        "csharp" => {
            g.line("static void Main() {");
        }
        _ => {}
    }
    g.indent += 1;
    for s in &prog.stmts {
        if matches!(s, Node::Fn(_)) {
            continue;
        }
        if let Node::Let {
            name,
            val,
            global: true,
            ..
        } = s
        {
            // 💡 静的フィールド初期化はクラス定義位置で実行する
            let v = g.expr(val)?;
            if target == "rust" {
                g.line(&format!(
                    "{{ let _uni_v = {}; UNI_STATIC_{}.with(|c| *c.borrow_mut() = _uni_v); }}",
                    v, name
                ));
            } else {
                let escaped = g.ident_name(name);
                g.line(&format!("{} = {};", escaped, v));
            }
            continue;
        }
        g.stmt(s)?;
    }
    g.indent -= 1;
    g.line("}");
    if target == "java" || target == "csharp" {
        g.line("}");
    }
    Ok(g.sb)
}

impl TypedGen {
    // 💡 クラスメソッドの振り分け関数を生成する
    fn dispatch(&mut self, classes: &[Rc<ClassDecl>]) {
        match self.target.as_str() {
            "rust" => {
                self.line("fn uni_call_method(obj: V, name: V, args: Vec<V>) -> V {");
                self.indent += 1;
                self.line("match format!(\"{}.{}\", s(&index(obj.clone(), V::Str(\"__class\".to_string()))), s(&name)).as_str() {");
                for c in classes {
                    for m in &c.methods {
                        if m.name == "init" {
                            continue;
                        }
                        let mut call_args = vec!["obj".to_string()];
                        for i in 0..m.params.len() {
                            call_args.push(format!("args[{}].clone()", i));
                        }
                        self.line(&format!(
                            "{} => {}({}),",
                            go_quote(&format!("{}.{}", c.name, m.name)),
                            format!("{}_{}", c.name, m.name),
                            call_args.join(", ")
                        ));
                    }
                }
                self.line("_ => panic!(\"未定義のメソッド\"),");
                self.line("}");
                self.indent -= 1;
                self.line("}");
            }
            "java" => {
                self.line("static Object callMethod(Object obj, Object name, Object... args) {");
                self.indent += 1;
                self.line("switch (s(index(obj, \"__class\")) + \".\" + s(name)) {");
                for c in classes {
                    for m in &c.methods {
                        if m.name == "init" {
                            continue;
                        }
                        let mut call_args = vec!["obj".to_string()];
                        for i in 0..m.params.len() {
                            call_args.push(format!("args[{}]", i));
                        }
                        self.line(&format!(
                            "case {}: return {}({});",
                            go_quote(&format!("{}.{}", c.name, m.name)),
                            format!("{}_{}", c.name, m.name),
                            call_args.join(", ")
                        ));
                    }
                }
                self.line("default: throw new RuntimeException(\"未定義のメソッド\");");
                self.line("}");
                self.indent -= 1;
                self.line("}");
            }
            "csharp" => {
                self.line(
                    "static object CallMethod(object obj, object name, params object[] args) {",
                );
                self.indent += 1;
                self.line("switch (S(Index(obj, \"__class\")) + \".\" + S(name)) {");
                for c in classes {
                    for m in &c.methods {
                        if m.name == "init" {
                            continue;
                        }
                        let mut call_args = vec!["obj".to_string()];
                        for i in 0..m.params.len() {
                            call_args.push(format!("args[{}]", i));
                        }
                        self.line(&format!(
                            "case {}: return {}({});",
                            go_quote(&format!("{}.{}", c.name, m.name)),
                            format!("{}_{}", c.name, m.name),
                            call_args.join(", ")
                        ));
                    }
                }
                self.line("default: throw new Exception(\"未定義のメソッド\");");
                self.line("}");
                self.indent -= 1;
                self.line("}");
            }
            _ => {}
        }
    }

    // 💡 ident_name はターゲット予約語をエスケープする
    fn ident_name(&self, name: &str) -> String {
        match self.target.as_str() {
            "csharp" => match name {
                "abstract" | "as" | "base" | "bool" | "break" | "byte" | "case" | "catch"
                | "char" | "checked" | "class" | "const" | "continue" | "decimal" | "default"
                | "delegate" | "do" | "double" | "else" | "enum" | "event" | "explicit"
                | "extern" | "false" | "finally" | "fixed" | "float" | "for" | "foreach"
                | "goto" | "if" | "implicit" | "in" | "int" | "interface" | "internal" | "is"
                | "lock" | "long" | "namespace" | "new" | "null" | "object" | "operator"
                | "out" | "override" | "params" | "private" | "protected" | "public"
                | "readonly" | "ref" | "return" | "sbyte" | "sealed" | "short" | "sizeof"
                | "stackalloc" | "static" | "string" | "struct" | "switch" | "this" | "throw"
                | "true" | "try" | "typeof" | "uint" | "ulong" | "unchecked" | "unsafe"
                | "ushort" | "using" | "virtual" | "void" | "volatile" | "while" => {
                    format!("@{}", name)
                }
                _ => name.to_string(),
            },
            "java" => match name {
                "abstract" | "assert" | "boolean" | "break" | "byte" | "case" | "catch"
                | "char" | "class" | "const" | "continue" | "default" | "do" | "double"
                | "else" | "enum" | "extends" | "final" | "finally" | "float" | "for" | "goto"
                | "if" | "implements" | "import" | "instanceof" | "int" | "interface" | "long"
                | "native" | "new" | "package" | "private" | "protected" | "public" | "return"
                | "short" | "static" | "strictfp" | "super" | "switch" | "synchronized"
                | "this" | "throw" | "throws" | "transient" | "try" | "void" | "volatile"
                | "while" | "true" | "false" | "null" | "var" | "yield" | "record" | "sealed"
                | "permits" => format!("{}_uni", name),
                _ => name.to_string(),
            },
            "rust" => match name {
                "as" | "break" | "const" | "continue" | "else" | "enum" | "extern" | "false"
                | "fn" | "for" | "if" | "impl" | "in" | "let" | "loop" | "match" | "mod"
                | "move" | "mut" | "pub" | "ref" | "return" | "static" | "struct" | "trait"
                | "true" | "type" | "unsafe" | "use" | "where" | "while" | "async" | "await"
                | "dyn" | "abstract" | "become" | "box" | "do" | "final" | "macro" | "override"
                | "priv" | "typeof" | "unsized" | "virtual" | "yield" | "try" => {
                    format!("r#{}", name)
                }
                "self" | "Self" | "super" | "crate" => format!("{}_uni", name),
                _ => name.to_string(),
            },
            _ => name.to_string(),
        }
    }

    // 💡 fnHeader は関数名と引数名から宣言行を作る
    fn fn_header(&self, name: &str, param_names: &[String]) -> String {
        let mut params = vec![String::new(); param_names.len()];
        for (i, p) in param_names.iter().enumerate() {
            match self.target.as_str() {
                "rust" => params[i] = format!("{}: V", self.ident_name(p)),
                "java" => params[i] = format!("Object {}", self.ident_name(p)),
                "csharp" => params[i] = format!("object {}", self.ident_name(p)),
                _ => {}
            }
        }
        match self.target.as_str() {
            "rust" => format!("fn {}({}) -> V {{", self.ident_name(name), params.join(", ")),
            "java" => format!(
                "static Object {}({}) {{",
                self.ident_name(name),
                params.join(", ")
            ),
            _ => format!(
                "static object {}({}) {{",
                self.ident_name(name),
                params.join(", ")
            ),
        }
    }

    // 💡 関数宣言を生成する
    fn fn_(&mut self, f: &FnDecl) -> Result<(), String> {
        if f.async_ {
            return self.async_fn(f);
        }
        let header = self.fn_header(&f.name, &f.params);
        self.line(&header);
        self.indent += 1;
        let mut abrupt = false;
        for s in &f.body {
            self.stmt(s)?;
            if self.target == "java" && lower::ends_with_exit(std::slice::from_ref(s)) {
                abrupt = true;
                break;
            }
        }
        if !abrupt && !lower::ends_with_exit(&f.body) {
            if self.target == "rust" {
                self.line("V::Null");
            } else {
                self.line("return null;");
            }
        }
        self.indent -= 1;
        self.line("}");
        Ok(())
    }

    // 💡 asyncFn は本体を impl 関数へ分け、呼び出し側は遅延実行タスクを返す
    // 💡 本体は await 時まで実行されず、例外も await 時点で伝播する
    fn async_fn(&mut self, f: &FnDecl) -> Result<(), String> {
        let mut impl_params = f.params.clone();
        if self.target == "rust" {
            // 💡 Rust は引数への代入を許すため可変ローカルへ受け直す
            impl_params = f.params.iter().map(|p| format!("{}__uni_arg", p)).collect();
        }
        let header = self.fn_header(&lower::async_impl_name(&f.name), &impl_params);
        self.line(&header);
        self.indent += 1;
        if self.target == "rust" {
            for p in &f.params {
                self.line(&format!(
                    "let mut {}: V = {};",
                    self.ident_name(p),
                    self.ident_name(&format!("{}__uni_arg", p))
                ));
            }
        }
        for s in &f.body {
            self.stmt(s)?;
        }
        if !lower::ends_with_exit(&f.body) {
            if self.target == "rust" {
                self.line("V::Null");
            } else {
                self.line("return null;");
            }
        }
        self.indent -= 1;
        self.line("}");
        let header = self.fn_header(&f.name, &f.params);
        self.line(&header);
        self.indent += 1;
        let joined = f
            .params
            .iter()
            .map(|p| self.ident_name(p))
            .collect::<Vec<_>>()
            .join(", ");
        match self.target.as_str() {
            "rust" => {
                self.line(&format!(
                    "return uni_make_task(Box::new(move || {}({})));",
                    self.ident_name(&lower::async_impl_name(&f.name)),
                    joined
                ));
            }
            "java" => {
                self.line(&format!(
                    "return new UniTask(() -> {}({}));",
                    self.ident_name(&lower::async_impl_name(&f.name)),
                    joined
                ));
            }
            "csharp" => {
                self.line(&format!(
                    "return new UniTask(() => {}({}));",
                    self.ident_name(&lower::async_impl_name(&f.name)),
                    joined
                ));
            }
            _ => {}
        }
        self.indent -= 1;
        self.line("}");
        Ok(())
    }

    // 💡 字下げを一段深くして文列を生成する
    fn block(&mut self, stmts: &[Node]) -> Result<(), String> {
        self.indent += 1;
        for s in stmts {
            self.stmt(s)?;
            if self.target == "java" && lower::ends_with_exit(std::slice::from_ref(s)) {
                break;
            }
        }
        self.indent -= 1;
        Ok(())
    }

    // 💡 真偽判定の呼び出しで包む
    fn truthy_wrap(&self, c: &str) -> String {
        match self.target.as_str() {
            "rust" => format!("truthy(&{})", c),
            "java" => format!("truthy({})", c),
            "csharp" => format!("Truthy({})", c),
            _ => c.to_string(),
        }
    }

    // 💡 文を生成する
    fn stmt(&mut self, s: &Node) -> Result<(), String> {
        match s {
            Node::Let {
                name, val, global, ..
            } => {
                let v = self.expr(val)?;
                match self.target.as_str() {
                    "rust" => {
                        let escaped = self.ident_name(name);
                        self.line(&format!("let mut {}: V = {};", escaped, v))
                    }
                    "java" => {
                        let escaped = self.ident_name(name);
                        if *global {
                            self.line(&format!("static Object {};", escaped));
                        } else {
                            self.line(&format!("Object {} = {};", escaped, v));
                        }
                    }
                    "csharp" => {
                        let escaped = self.ident_name(name);
                        if *global {
                            self.line(&format!("static object {};", escaped));
                        } else {
                            self.line(&format!("object {} = {};", escaped, v));
                        }
                    }
                    _ => {}
                }
            }
            Node::Assign { target, val } => {
                let v = self.expr(val)?;
                if let Node::Ident(name) = &**target {
                    if self.target == "rust" && self.globals.contains(name) {
                        // 💡 右辺を先に評価してから借りる（C.count = C.count + 1 対策）
                        self.line(&format!(
                            "{{ let _uni_v = {}; UNI_STATIC_{}.with(|c| *c.borrow_mut() = _uni_v); }}",
                            v, name
                        ));
                    } else {
                        let escaped = self.ident_name(name);
                        self.line(&format!("{} = {};", escaped, v));
                    }
                } else if let Node::Index { obj, idx } = &**target {
                    let o = self.expr(obj)?;
                    let iv = self.expr(idx)?;
                    match self.target.as_str() {
                        "rust" => self.line(&format!("setindex({}, {}, {});", o, iv, v)),
                        "java" => self.line(&format!("setindex({}, {}, {});", o, iv, v)),
                        "csharp" => self.line(&format!("SetIndex({}, {}, {});", o, iv, v)),
                        _ => {}
                    }
                } else {
                    return Err(format!("{}変換では添字代入は未対応です", self.target));
                }
            }
            Node::ExprStmt { val } => {
                let v = self.expr(val)?;
                self.line(&format!("{};", v));
            }
            Node::If { cond, then, else_ } => {
                let c = self.expr(cond)?;
                if self.target == "rust" {
                    let wrapped = self.truthy_wrap(&c);
                    self.line(&format!("if {} {{", wrapped));
                } else {
                    let wrapped = self.truthy_wrap(&c);
                    self.line(&format!("if ({}) {{", wrapped));
                }
                self.block(then)?;
                if !else_.is_empty() {
                    self.line("} else {");
                    self.block(else_)?;
                }
                self.line("}");
            }
            Node::While { cond, body } => {
                let c = self.expr(cond)?;
                if self.target == "rust" {
                    let wrapped = self.truthy_wrap(&c);
                    self.line(&format!("while {} {{", wrapped));
                } else {
                    let wrapped = self.truthy_wrap(&c);
                    self.line(&format!("while ({}) {{", wrapped));
                }
                self.block(body)?;
                self.line("}");
            }
            Node::For { var, iter, body } => {
                let iter = self.expr(iter)?;
                match self.target.as_str() {
                    "rust" => {
                        let escaped = self.ident_name(var);
                        self.line(&format!("for {} in list({}) {{", escaped, iter))
                    }
                    "java" => {
                        let escaped = self.ident_name(var);
                        self.line(&format!("for (Object {} : list({})) {{", escaped, iter))
                    }
                    "csharp" => {
                        let escaped = self.ident_name(var);
                        self.line(&format!("foreach (object {} in ListOf({})) {{", escaped, iter))
                    }
                    _ => {}
                }
                self.block(body)?;
                self.line("}");
            }
            Node::Return { val } => {
                // 💡 値なし return は Go版の Null 式と同等に扱う
                let v = match val {
                    Some(val) => self.expr(val)?,
                    None => {
                        if self.target == "rust" {
                            "V::Null".to_string()
                        } else {
                            "null".to_string()
                        }
                    }
                };
                if self.target == "rust" {
                    self.line(&format!("return {};", v));
                } else {
                    self.line(&format!("return {};", v));
                }
            }
            Node::Break => {
                self.line("break;");
            }
            Node::Continue => {
                self.line("continue;");
            }
            Node::Throw(val) => {
                let v = self.expr(val)?;
                match self.target.as_str() {
                    "rust" => self.line(&format!("panic!(\"{{}}\", s(&{}));", v)),
                    "java" => self.line(&format!("throw new RuntimeException(s({}));", v)),
                    "csharp" => self.line(&format!("throw new Exception(S({}));", v)),
                    _ => {}
                }
            }
            Node::Try {
                body,
                catch_var,
                catch,
                finally,
                ..
            } => {
                let catch_var = if catch_var.is_empty() {
                    "_e"
                } else {
                    catch_var.as_str()
                };
                match self.target.as_str() {
                    "rust" => {
                        self.line(
                            "match std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {",
                        );
                        self.block(body)?;
                        self.line("})) {");
                        self.indent += 1;
                        self.line("Ok(_) => {}");
                        self.line("Err(_ex) => {");
                        self.indent += 1;
                        let escaped = self.ident_name(catch_var);
                        self.line(&format!("let mut {}: V = V::Str(if let Some(x) = _ex.downcast_ref::<String>() {{ x.clone() }} else if let Some(x) = _ex.downcast_ref::<&str>() {{ x.to_string() }} else {{ String::new() }});", escaped));
                        for st in catch {
                            self.stmt(st)?;
                        }
                        self.indent -= 1;
                        self.line("}");
                        self.indent -= 1;
                        self.line("}");
                        if !finally.is_empty() {
                            self.line("{");
                            self.block(finally)?;
                            self.line("}");
                        }
                    }
                    "java" => {
                        self.temp += 1;
                        let ex_name = format!("_ex{}", self.temp);
                        self.line("try {");
                        self.block(body)?;
                        self.line(&format!("}} catch (RuntimeException {}) {{", ex_name));
                        self.indent += 1;
                        let escaped = self.ident_name(catch_var);
                        self.line(&format!("Object {} = {}.getMessage();", escaped, ex_name));
                        self.indent -= 1;
                        self.block(catch)?;
                        if !finally.is_empty() {
                            self.line("} finally {");
                            self.block(finally)?;
                        }
                        self.line("}");
                    }
                    "csharp" => {
                        self.temp += 1;
                        let ex_name = format!("_ex{}", self.temp);
                        self.line("try {");
                        self.block(body)?;
                        self.line(&format!("}} catch (Exception {}) {{", ex_name));
                        self.indent += 1;
                        let escaped = self.ident_name(catch_var);
                        self.line(&format!("object {} = {}.Message;", escaped, ex_name));
                        self.indent -= 1;
                        self.block(catch)?;
                        if !finally.is_empty() {
                            self.line("} finally {");
                            self.block(finally)?;
                        }
                        self.line("}");
                    }
                    _ => {}
                }
            }
            _ => {
                return Err(format!("変換未対応の構文です: {}", go_type_name(s)));
            }
        }
        Ok(())
    }

    // 💡 数値リテラルを生成する（Go版 FormatFloat 'g' 相当）
    fn num(&self, v: f64) -> String {
        let mut s = go_format_float_g(v);
        match self.target.as_str() {
            "rust" => {
                if !s.contains('.') {
                    s.push_str(".0");
                }
                format!("V::Num({})", s)
            }
            "java" => {
                if !s.contains('.') {
                    s.push_str(".0");
                }
                s
            }
            "csharp" => {
                if !s.contains('.') {
                    s.push_str(".0");
                }
                s
            }
            _ => s,
        }
    }

    // 💡 式を生成する
    fn expr(&mut self, n: &Node) -> Result<String, String> {
        match n {
            Node::Await(val) => {
                let v = self.expr(val)?;
                match self.target.as_str() {
                    "rust" => Ok(format!("uni_await({})", v)),
                    "java" => Ok(format!("uniAwait({})", v)),
                    _ => Ok(format!("UniAwait({})", v)),
                }
            }
            Node::Num(v) => Ok(self.num(*v)),
            Node::Str(v) => {
                if self.target == "rust" {
                    Ok(format!("V::Str({}.to_string())", go_quote(v)))
                } else {
                    Ok(go_quote(v))
                }
            }
            Node::Bool(v) => {
                if self.target == "rust" {
                    Ok(format!("V::Bool({})", v))
                } else {
                    Ok(format!("{}", v))
                }
            }
            Node::Null => {
                if self.target == "rust" {
                    Ok("V::Null".to_string())
                } else {
                    Ok("null".to_string())
                }
            }
            Node::Ident(name) => {
                if self.target == "rust" {
                    if self.globals.contains(name) {
                        return Ok(format!("UNI_STATIC_{}.with(|c| c.borrow().clone())", name));
                    }
                    Ok(format!("{}.clone()", self.ident_name(name)))
                } else {
                    Ok(self.ident_name(name))
                }
            }
            Node::List(elems) => {
                let mut parts: Vec<String> = Vec::new();
                for e in elems {
                    parts.push(self.expr(e)?);
                }
                match self.target.as_str() {
                    "rust" => Ok(format!(
                        "V::List(std::rc::Rc::new(std::cell::RefCell::new(vec![{}])))",
                        parts.join(", ")
                    )),
                    "java" => Ok(format!("listOf({})", parts.join(", "))),
                    "csharp" => Ok(format!("ListLit({})", parts.join(", "))),
                    _ => Err(format!("変換未対応の式です: {}", go_type_name(n))),
                }
            }
            Node::Dict { keys, vals } => {
                let mut parts: Vec<String> = Vec::new();
                for (i, k) in keys.iter().enumerate() {
                    let v = self.expr(&vals[i])?;
                    match self.target.as_str() {
                        "rust" => parts.push(format!("({}.to_string(), {})", go_quote(k), v)),
                        "java" | "csharp" => parts.push(format!("{}, {}", go_quote(k), v)),
                        _ => {}
                    }
                }
                match self.target.as_str() {
                    "rust" => Ok(format!(
                        "V::Dict(std::rc::Rc::new(std::cell::RefCell::new(std::collections::BTreeMap::from([{}]))))",
                        parts.join(", ")
                    )),
                    "java" => Ok(format!("dictOf({})", parts.join(", "))),
                    "csharp" => Ok(format!("DictOf({})", parts.join(", "))),
                    _ => Err(format!("{}変換では辞書は未対応です", self.target)),
                }
            }
            Node::Index { obj, idx } => {
                let o = self.expr(obj)?;
                let idx = self.expr(idx)?;
                match self.target.as_str() {
                    "rust" => Ok(format!("index({}, {})", o, idx)),
                    "java" => Ok(format!("index({}, {})", o, idx)),
                    "csharp" => Ok(format!("Index({}, {})", o, idx)),
                    _ => Err(format!("変換未対応の式です: {}", go_type_name(n))),
                }
            }
            Node::Unary { op, v } => {
                let v = self.expr(v)?;
                if op == "-" {
                    match self.target.as_str() {
                        "rust" => return Ok(format!("neg({})", v)),
                        "java" => return Ok(format!("neg({})", v)),
                        "csharp" => return Ok(format!("Neg({})", v)),
                        _ => {}
                    }
                }
                if self.target == "rust" {
                    return Ok(format!("V::Bool(!{})", self.truthy_wrap(&v)));
                }
                Ok(format!("(!{})", self.truthy_wrap(&v)))
            }
            Node::Binary { op, l, r } => {
                let l = self.expr(l)?;
                let r = self.expr(r)?;
                if op == "&&" || op == "||" {
                    if self.target == "rust" {
                        return Ok(format!(
                            "V::Bool({} {} {})",
                            self.truthy_wrap(&l),
                            op,
                            self.truthy_wrap(&r)
                        ));
                    }
                    return Ok(format!(
                        "({} {} {})",
                        self.truthy_wrap(&l),
                        op,
                        self.truthy_wrap(&r)
                    ));
                }
                // 💡 演算子名の対応表（Rust/Java/C# の順、未知の演算子は空）
                let names: [&str; 3] = match op.as_str() {
                    "+" => ["add", "add", "Add"],
                    "-" => ["sub", "sub", "Sub"],
                    "*" => ["mul", "mul", "Mul"],
                    "/" => ["div", "div", "Div"],
                    "%" => ["modv", "modv", "Mod"],
                    "==" => ["eq", "eq", "Eq"],
                    "!=" => ["ne", "ne", "Ne"],
                    "<" => ["lt", "lt", "Lt"],
                    "<=" => ["le", "le", "Le"],
                    ">" => ["gt", "gt", "Gt"],
                    ">=" => ["ge", "ge", "Ge"],
                    _ => ["", "", ""],
                };
                let idx = match self.target.as_str() {
                    "rust" => 0,
                    "java" => 1,
                    "csharp" => 2,
                    _ => 0,
                };
                Ok(format!("{}({}, {})", names[idx], l, r))
            }
            Node::Call { name, args, .. } => {
                let mut arg_strs: Vec<String> = Vec::new();
                for a in args {
                    arg_strs.push(self.expr(a)?);
                }
                let joined = arg_strs.join(", ");
                if name == "__callMethod" {
                    match self.target.as_str() {
                        "rust" => {
                            let rest = if arg_strs.len() > 2 {
                                format!("vec![{}]", arg_strs[2..].join(", "))
                            } else {
                                "vec![]".to_string()
                            };
                            return Ok(format!(
                                "uni_call_method({}, {}, {})",
                                arg_strs[0], arg_strs[1], rest
                            ));
                        }
                        "java" => return Ok(format!("callMethod({})", joined)),
                        "csharp" => return Ok(format!("CallMethod({})", joined)),
                        _ => {}
                    }
                }
                match name.as_str() {
                    "print" => match self.target.as_str() {
                        "rust" => {
                            if self.async_ {
                                // 💡 タスクは辞書マーカーで表すため表示だけ差し替える
                                let wrapped: Vec<String> = arg_strs
                                    .iter()
                                    .map(|a| format!("uni_task_str({})", a))
                                    .collect();
                                return Ok(format!("printv(vec![{}])", wrapped.join(", ")));
                            }
                            return Ok(format!("printv(vec![{}])", joined));
                        }
                        "java" => return Ok(format!("printv({})", joined)),
                        "csharp" => return Ok(format!("Print({})", joined)),
                        _ => {}
                    },
                    "len" => match self.target.as_str() {
                        "rust" => return Ok(format!("lenv({})", joined)),
                        "java" => return Ok(format!("lenv({})", joined)),
                        "csharp" => return Ok(format!("Len({})", joined)),
                        _ => {}
                    },
                    "range" => match self.target.as_str() {
                        "rust" => return Ok(format!("rangev({})", joined)),
                        "java" => return Ok(format!("rangev({})", joined)),
                        "csharp" => return Ok(format!("Range({})", joined)),
                        _ => {}
                    },
                    "str" => match self.target.as_str() {
                        "rust" => {
                            if self.async_ && !arg_strs.is_empty() {
                                return Ok(format!("strv(uni_task_str({}))", arg_strs[0]));
                            }
                            return Ok(format!("strv({})", joined));
                        }
                        "java" => return Ok(format!("strv({})", joined)),
                        "csharp" => return Ok(format!("Str({})", joined)),
                        _ => {}
                    },
                    "int" => match self.target.as_str() {
                        "rust" => return Ok(format!("intv({})", joined)),
                        "java" => return Ok(format!("intv({})", joined)),
                        "csharp" => return Ok(format!("Int({})", joined)),
                        _ => {}
                    },
                    "push" => match self.target.as_str() {
                        "rust" => return Ok(format!("pushv({})", joined)),
                        "java" => return Ok(format!("pushv({})", joined)),
                        "csharp" => return Ok(format!("Push({})", joined)),
                        _ => {}
                    },
                    _ => {}
                }
                Ok(format!("{}({})", self.ident_name(name), joined))
            }
            _ => Err(format!("変換未対応の式です: {}", go_type_name(n))),
        }
    }
}

// 💡 Go版の %T 表記（エラーメッセージ用）
fn go_type_name(n: &Node) -> &'static str {
    match n {
        Node::Let { .. } => "*main.Let",
        Node::Assign { .. } => "*main.Assign",
        Node::ExprStmt { .. } => "*main.ExprStmt",
        Node::If { .. } => "*main.If",
        Node::While { .. } => "*main.While",
        Node::For { .. } => "*main.For",
        Node::Fn(_) => "*main.Fn",
        Node::Return { .. } => "*main.Return",
        Node::Break => "*main.Break",
        Node::Continue => "*main.Continue",
        Node::Num(_) => "*main.Num",
        Node::Str(_) => "*main.Str",
        Node::Bool(_) => "*main.Bool",
        Node::Null => "*main.Null",
        Node::Ident(_) => "*main.Ident",
        Node::List(_) => "*main.List",
        Node::Dict { .. } => "*main.Dict",
        Node::Index { .. } => "*main.Index",
        Node::Call { .. } => "*main.Call",
        Node::Binary { .. } => "*main.Binary",
        Node::Unary { .. } => "*main.Unary",
        Node::Await(_) => "*main.Await",
        Node::Class(_) => "*main.Class",
        Node::Throw(_) => "*main.Throw",
        Node::Try { .. } => "*main.Try",
        Node::Member { .. } => "*main.Member",
        Node::MethodCall { .. } => "*main.MethodCall",
        Node::Lambda { .. } => "*main.Lambda",
        Node::CallExpr { .. } => "*main.CallExpr",
    }
}

// 💡 Go版 strconv.FormatFloat(v, 'g', -1, 64) 相当の最短表記
fn go_format_float_g(v: f64) -> String {
    if v.is_nan() {
        return "NaN".to_string();
    }
    if v.is_infinite() {
        return if v > 0.0 {
            "+Inf".to_string()
        } else {
            "-Inf".to_string()
        };
    }
    let sign = if v.is_sign_negative() { "-" } else { "" };
    let a = v.abs();
    if a == 0.0 {
        return format!("{}0", sign);
    }
    // 💡 Rust の指数表記から最短の数字列と小数点位置を取り出す
    let e_str = format!("{:e}", a);
    let (mantissa, exp_str) = e_str.split_once('e').unwrap();
    let exp: i32 = exp_str.parse().unwrap();
    let digits: String = mantissa.chars().filter(|c| *c != '.').collect();
    let dp = exp + 1;
    if exp < -4 || exp >= 6 {
        // 💡 指数表記（指数は符号付き2桁以上）
        let mut out = String::new();
        out.push_str(sign);
        out.push_str(&digits[..1]);
        if digits.len() > 1 {
            out.push('.');
            out.push_str(&digits[1..]);
        }
        out.push('e');
        out.push(if exp < 0 { '-' } else { '+' });
        out.push_str(&format!("{:02}", exp.abs()));
        out
    } else if dp <= 0 {
        format!("{}0.{}{}", sign, "0".repeat((-dp) as usize), digits)
    } else if (dp as usize) >= digits.len() {
        format!(
            "{}{}{}",
            sign,
            digits,
            "0".repeat(dp as usize - digits.len())
        )
    } else {
        format!(
            "{}{}.{}",
            sign,
            &digits[..dp as usize],
            &digits[dp as usize..]
        )
    }
}

// 💡 Go版 strconv.Quote / %q 相当の二重引用符文字列
fn go_quote(s: &str) -> String {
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
            _ => {
                if go_is_print(c) {
                    out.push(c);
                } else {
                    let r = c as u32;
                    if r < 0x80 {
                        out.push_str(&format!("\\x{:02x}", r));
                    } else if r < 0x10000 {
                        out.push_str(&format!("\\u{:04x}", r));
                    } else {
                        out.push_str(&format!("\\U{:08x}", r));
                    }
                }
            }
        }
    }
    out.push('"');
    out
}

// 💡 Go版 unicode.IsPrint の近似（std のみのため主な非表示文字を列挙）
fn go_is_print(c: char) -> bool {
    let r = c as u32;
    if r < 0x20 || (0x7f..0xa0).contains(&r) {
        return false;
    }
    if c == ' ' {
        return true;
    }
    // 💡 空白類（ASCII 空白以外）・書式文字・私用領域・非文字は非表示
    !matches!(
        r,
        0x00a0
            | 0x00ad
            | 0x061c
            | 0x1680
            | 0x180e
            | 0x2000..=0x200f
            | 0x2028..=0x202e
            | 0x205f
            | 0x2060..=0x2064
            | 0x2066..=0x206f
            | 0x3000
            | 0x202f
            | 0xe000..=0xf8ff
            | 0xfdd0..=0xfdef
            | 0xfeff
            | 0xfff9..=0xfffb
            | 0xf0000..=0xffffd
            | 0x100000..=0x10fffd
    ) && (r & 0xfffe) != 0xfffe
}

// 📌 Rust/Java/C# 生成コード用タスク（遅延実行・結果キャッシュ・例外は await 時）
const RUST_ASYNC_PRELUDE: &str = r#"struct UniTaskState { run: Option<Box<dyn FnOnce() -> V>>, done: bool, running: bool, val: V, err: Option<String> }
thread_local! {
    static UNI_TASKS: std::cell::RefCell<std::collections::HashMap<i64, std::rc::Rc<std::cell::RefCell<UniTaskState>>>> = std::cell::RefCell::new(std::collections::HashMap::new());
    static UNI_TASK_NEXT: std::cell::Cell<i64> = std::cell::Cell::new(1);
}
fn uni_make_task(run: Box<dyn FnOnce() -> V>) -> V {
    let id = UNI_TASK_NEXT.with(|c| { let id = c.get(); c.set(id + 1); id });
    let state = std::rc::Rc::new(std::cell::RefCell::new(UniTaskState { run: Some(run), done: false, running: false, val: V::Null, err: None }));
    UNI_TASKS.with(|m| { m.borrow_mut().insert(id, state); });
    V::Dict(std::rc::Rc::new(std::cell::RefCell::new(std::collections::BTreeMap::from([("__uni_task".to_string(), V::Num(id as f64)), ("__uni_task_magic".to_string(), V::Str("uni-task".to_string()))]))))
}
fn uni_task_id(v: &V) -> Option<i64> {
    if let V::Dict(m) = v {
        let m = m.borrow();
        if matches!(m.get("__uni_task_magic"), Some(V::Str(x)) if x == "uni-task") {
            if let Some(V::Num(n)) = m.get("__uni_task") { return Some(*n as i64); }
        }
    }
    None
}
fn uni_task_str(v: V) -> V { if uni_task_id(&v).is_some() { V::Str("<task>".to_string()) } else { v } }
fn uni_await(v: V) -> V {
    let id = match uni_task_id(&v) { Some(i) => i, None => return v };
    let state = match UNI_TASKS.with(|m| m.borrow().get(&id).cloned()) { Some(s) => s, None => return v };
    let run = {
        let mut b = state.borrow_mut();
        if b.done {
            if let Some(e) = &b.err { panic!("{}", e.clone()); }
            return b.val.clone();
        }
        if b.running { panic!("タスクの再帰的な await はできません"); }
        b.running = true;
        b.run.take()
    };
    match run {
        Some(f) => match std::panic::catch_unwind(std::panic::AssertUnwindSafe(f)) {
            Ok(val) => {
                let mut b = state.borrow_mut();
                b.running = false; b.done = true; b.val = val.clone();
                val
            }
            Err(e) => {
                let msg = if let Some(x) = e.downcast_ref::<String>() { x.clone() } else if let Some(x) = e.downcast_ref::<&str>() { x.to_string() } else { String::new() };
                {
                    let mut b = state.borrow_mut();
                    b.running = false; b.done = true; b.err = Some(msg.clone());
                }
                panic!("{}", msg);
            }
        },
        None => V::Null,
    }
}

"#;

const JAVA_ASYNC_PRELUDE: &str = r#"    static class UniTask {
        java.util.function.Supplier<Object> run;
        boolean done = false;
        boolean running = false;
        Object val = null;
        RuntimeException err = null;
        UniTask(java.util.function.Supplier<Object> run) { this.run = run; }
        Object await() {
            if (!done) {
                if (running) throw new RuntimeException("タスクの再帰的な await はできません");
                running = true;
                try { val = run.get(); } catch (RuntimeException e) { err = e; }
                running = false;
                done = true;
            }
            if (err != null) throw err;
            return val;
        }
        public String toString() { return "<task>"; }
    }
    static Object uniAwait(Object v) { return v instanceof UniTask ? ((UniTask) v).await() : v; }
"#;

const CSHARP_ASYNC_PRELUDE: &str = r#"    class UniTask {
        Func<object> run;
        bool done = false;
        bool running = false;
        object val = null;
        Exception err = null;
        public UniTask(Func<object> run) { this.run = run; }
        public object Await() {
            if (!done) {
                if (running) throw new Exception("タスクの再帰的な await はできません");
                running = true;
                try { val = run(); } catch (Exception e) { err = e; }
                running = false;
                done = true;
            }
            if (err != null) throw err;
            return val;
        }
        public override string ToString() { return "<task>"; }
    }
    static object UniAwait(object v) { return v is UniTask ? ((UniTask) v).Await() : v; }
"#;

const RUST_PRELUDE: &str = r#"#[derive(Clone, Debug)]
enum V { Null, Bool(bool), Num(f64), Str(String), List(std::rc::Rc<std::cell::RefCell<Vec<V>>>), Dict(std::rc::Rc<std::cell::RefCell<std::collections::BTreeMap<String, V>>>) }
fn s(v: &V) -> String {
    match v {
        V::Null => "null".to_string(),
        V::Bool(b) => b.to_string(),
        V::Num(n) => if n.fract() == 0.0 { format!("{}", *n as i64) } else { format!("{}", n) },
        V::Str(x) => x.clone(),
        V::List(xs) => format!("[{}]", xs.borrow().iter().map(|e| s(e)).collect::<Vec<_>>().join(", ")),
        V::Dict(m) => if m.borrow().contains_key("__uni_lambda") && m.borrow().contains_key("__uni_env") { "<lambda>".to_string() } else { format!("{{{}}}", m.borrow().iter().filter(|(k, _)| !k.starts_with("_uni_priv_")).map(|(k, e)| format!("{}: {}", k, s(e))).collect::<Vec<_>>().join(", ")) },
    }
}
fn num(v: &V) -> f64 { match v { V::Num(n) => *n, V::Str(x) => x.parse().unwrap_or(0.0), _ => 0.0 } }
fn truthy(v: &V) -> bool { match v { V::Null => false, V::Bool(b) => *b, V::Num(n) => *n != 0.0, V::Str(x) => !x.is_empty(), _ => true } }
fn printv(args: Vec<V>) -> V { println!("{}", args.iter().map(|a| s(a)).collect::<Vec<_>>().join(" ")); V::Null }
fn add(a: V, b: V) -> V { if matches!(a, V::Str(_)) || matches!(b, V::Str(_)) { V::Str(s(&a) + &s(&b)) } else { V::Num(num(&a) + num(&b)) } }
fn sub(a: V, b: V) -> V { V::Num(num(&a) - num(&b)) }
fn mul(a: V, b: V) -> V { V::Num(num(&a) * num(&b)) }
fn div(a: V, b: V) -> V { V::Num(num(&a) / num(&b)) }
fn modv(a: V, b: V) -> V { V::Num(num(&a) % num(&b)) }
fn neg(a: V) -> V { V::Num(-num(&a)) }
fn eq(a: V, b: V) -> V { V::Bool(s(&a) == s(&b)) }
fn ne(a: V, b: V) -> V { V::Bool(s(&a) != s(&b)) }
fn lt(a: V, b: V) -> V { V::Bool(num(&a) < num(&b)) }
fn le(a: V, b: V) -> V { V::Bool(num(&a) <= num(&b)) }
fn gt(a: V, b: V) -> V { V::Bool(num(&a) > num(&b)) }
fn ge(a: V, b: V) -> V { V::Bool(num(&a) >= num(&b)) }
fn lenv(a: V) -> V { V::Num(match &a { V::List(xs) => xs.borrow().len() as f64, V::Str(x) => x.chars().count() as f64, V::Dict(m) => m.borrow().len() as f64, _ => 0.0 }) }
fn rangev(a: V) -> V { V::List(std::rc::Rc::new(std::cell::RefCell::new((0..num(&a) as i64).map(|i| V::Num(i as f64)).collect()))) }
fn list(a: V) -> Vec<V> { match a { V::List(xs) => xs.borrow().clone(), _ => vec![] } }
fn index(a: V, i: V) -> V { match a { V::List(xs) => xs.borrow()[num(&i) as usize].clone(), V::Str(x) => V::Str(x.chars().nth(num(&i) as usize).unwrap().to_string()), V::Dict(m) => m.borrow().get(&s(&i)).cloned().unwrap_or(V::Null), _ => V::Null } }
fn setindex(a: V, i: V, v: V) { match a { V::List(xs) => { xs.borrow_mut()[num(&i) as usize] = v; } V::Dict(m) => { m.borrow_mut().insert(s(&i), v); } _ => {} } }
fn strv(a: V) -> V { V::Str(s(&a)) }
fn intv(a: V) -> V { V::Num(num(&a).trunc()) }
fn pushv(a: V, b: V) -> V { let mut xs = list(a); xs.push(b); V::List(std::rc::Rc::new(std::cell::RefCell::new(xs))) }

"#;

const JAVA_PRELUDE_HEAD: &str = r#"import java.util.*;
public class Main {
    static String s(Object v) {
        if (v == null) return "null";
        if (v instanceof Double) { double d = (Double) v; return d == Math.floor(d) ? String.valueOf((long) d) : String.valueOf(d); }
        if (v instanceof List) { List<?> xs = (List<?>) v; List<String> p = new ArrayList<>(); for (Object e : xs) p.add(s(e)); return "[" + String.join(", ", p) + "]"; }
        if (v instanceof Map) { Map<?, ?> m = (Map<?, ?>) v; if (m.containsKey("__uni_lambda") && m.containsKey("__uni_env")) return "<lambda>"; List<String> p = new ArrayList<>(); for (Map.Entry<?, ?> e : m.entrySet()) { if (!String.valueOf(e.getKey()).startsWith("_uni_priv_")) p.add(e.getKey() + ": " + s(e.getValue())); } return "{" + String.join(", ", p) + "}"; }
        return String.valueOf(v);
    }
    static double num(Object v) { return v instanceof Number ? ((Number) v).doubleValue() : Double.parseDouble(String.valueOf(v)); }
    static boolean truthy(Object v) { if (v == null) return false; if (v instanceof Boolean) return (Boolean) v; if (v instanceof Number) return num(v) != 0; if (v instanceof String) return !((String) v).isEmpty(); return true; }
    static Object printv(Object... args) { List<String> p = new ArrayList<>(); for (Object a : args) p.add(s(a)); System.out.println(String.join(" ", p)); return null; }
    static Object add(Object a, Object b) { if (a instanceof String || b instanceof String) return s(a) + s(b); return num(a) + num(b); }
    static Object sub(Object a, Object b) { return num(a) - num(b); }
    static Object mul(Object a, Object b) { return num(a) * num(b); }
    static Object div(Object a, Object b) { return num(a) / num(b); }
    static Object modv(Object a, Object b) { return num(a) % num(b); }
    static Object neg(Object a) { return -num(a); }
    static Object eq(Object a, Object b) { return s(a).equals(s(b)); }
    static Object ne(Object a, Object b) { return !s(a).equals(s(b)); }
    static Object lt(Object a, Object b) { return num(a) < num(b); }
    static Object le(Object a, Object b) { return num(a) <= num(b); }
    static Object gt(Object a, Object b) { return num(a) > num(b); }
    static Object ge(Object a, Object b) { return num(a) >= num(b); }
    static Object lenv(Object a) { if (a instanceof List) return (double) ((List<?>) a).size(); if (a instanceof String) return (double) ((String) a).length(); if (a instanceof Map) return (double) ((Map<?, ?>) a).size(); return 0.0; }
    static Object rangev(Object a) { List<Object> o = new ArrayList<>(); for (int i = 0; i < num(a); i++) o.add((double) i); return o; }
    static List<Object> list(Object a) { return a instanceof List ? (List<Object>) a : new ArrayList<>(); }
    static List<Object> listOf(Object... xs) { return new ArrayList<>(Arrays.asList(xs)); }
    static Object index(Object a, Object i) { if (a instanceof List) return ((List<?>) a).get((int) num(i)); if (a instanceof String) return String.valueOf(((String) a).charAt((int) num(i))); if (a instanceof Map) return ((Map<?, ?>) a).get(s(i)); return null; }
    static Object strv(Object a) { return s(a); }
    static Object intv(Object a) { return Math.floor(num(a)); }
    static Object pushv(Object a, Object b) { List<Object> o = new ArrayList<>(list(a)); o.add(b); return o; }
    static Object dictOf(Object... kv) { Map<String, Object> m = new LinkedHashMap<>(); for (int i = 0; i + 1 < kv.length; i += 2) m.put(s(kv[i]), kv[i + 1]); return m; }
    static void setindex(Object a, Object i, Object v) { if (a instanceof List) ((List<Object>) a).set((int) num(i), v); else if (a instanceof Map) ((Map<String, Object>) a).put(s(i), v); }
"#;

const CSHARP_PRELUDE_HEAD: &str = r#"using System;
using System.Collections.Generic;
class Program {
    static string S(object v) {
        if (v == null) return "null";
        if (v is double) { double d = (double)v; return d == Math.Floor(d) ? ((long)d).ToString() : d.ToString(); }
        if (v is bool) return ((bool)v) ? "true" : "false";
        if (v is List<object>) { var p = new List<string>(); foreach (var e in (List<object>)v) p.Add(S(e)); return "[" + string.Join(", ", p) + "]"; }
        if (v is Dictionary<string, object>) { var m = (Dictionary<string, object>)v; if (m.ContainsKey("__uni_lambda") && m.ContainsKey("__uni_env")) return "<lambda>"; var p = new List<string>(); foreach (var kv in m) { if (!kv.Key.StartsWith("_uni_priv_")) p.Add(kv.Key + ": " + S(kv.Value)); } return "{" + string.Join(", ", p) + "}"; }
        return v.ToString();
    }
    static double Num(object v) { return v is double ? (double)v : double.Parse(S(v)); }
    static bool Truthy(object v) { if (v == null) return false; if (v is bool) return (bool)v; if (v is double) return Num(v) != 0; if (v is string) return ((string)v).Length > 0; return true; }
    static object Print(params object[] args) { var p = new List<string>(); foreach (var a in args) p.Add(S(a)); Console.WriteLine(string.Join(" ", p)); return null; }
    static object Add(object a, object b) { if (a is string || b is string) return S(a) + S(b); return Num(a) + Num(b); }
    static object Sub(object a, object b) { return Num(a) - Num(b); }
    static object Mul(object a, object b) { return Num(a) * Num(b); }
    static object Div(object a, object b) { return Num(a) / Num(b); }
    static object Mod(object a, object b) { return Num(a) % Num(b); }
    static object Neg(object a) { return -Num(a); }
    static object Eq(object a, object b) { return S(a) == S(b); }
    static object Ne(object a, object b) { return S(a) != S(b); }
    static object Lt(object a, object b) { return Num(a) < Num(b); }
    static object Le(object a, object b) { return Num(a) <= Num(b); }
    static object Gt(object a, object b) { return Num(a) > Num(b); }
    static object Ge(object a, object b) { return Num(a) >= Num(b); }
    static object Len(object a) { if (a is List<object>) return (double)((List<object>)a).Count; if (a is string) return (double)((string)a).Length; if (a is Dictionary<string, object>) return (double)((Dictionary<string, object>)a).Count; return 0.0; }
    static object Range(object a) { var o = new List<object>(); for (int i = 0; i < Num(a); i++) o.Add((double)i); return o; }
    static List<object> ListLit(params object[] xs) { return new List<object>(xs); }
    static List<object> ListOf(object a) { return a is List<object> ? (List<object>)a : new List<object>(); }
    static object Index(object a, object i) { if (a is List<object>) return ((List<object>)a)[(int)Num(i)]; if (a is string) return ((string)a)[(int)Num(i)].ToString(); if (a is Dictionary<string, object>) { object v; return ((Dictionary<string, object>)a).TryGetValue(S(i), out v) ? v : null; } return null; }
    static object Str(object a) { return S(a); }
    static object Int(object a) { return Math.Floor(Num(a)); }
    static object Push(object a, object b) { var o = new List<object>(ListOf(a)); o.Add(b); return o; }
    static object DictOf(params object[] kv) { var m = new Dictionary<string, object>(); for (int i = 0; i + 1 < kv.Length; i += 2) m[S(kv[i])] = kv[i + 1]; return m; }
    static void SetIndex(object a, object i, object v) { if (a is List<object>) ((List<object>)a)[(int)Num(i)] = v; else if (a is Dictionary<string, object>) ((Dictionary<string, object>)a)[S(i)] = v; }
"#;
