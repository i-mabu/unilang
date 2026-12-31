// 📌 Kotlin/Swift/C/C++ 生成
use std::borrow::Borrow;

use crate::ast::{ClassDecl, FnDecl, Node, Program};
use crate::gen2prelude::{CPP_PRELUDE, C_PRELUDE, KOTLIN_PRELUDE, SWIFT_PRELUDE};
use crate::lower;

// 💡 生成状態（対象言語・出力・インデント・一時変数番号・非同期有無）
struct Gen2 {
    target: String,
    sb: String,
    indent: usize,
    temp: i64,
    async_: bool,
}

impl Gen2 {
    // 💡 現在のインデントで1行出す
    fn line(&mut self, s: &str) {
        self.sb.push_str(&"    ".repeat(self.indent));
        self.sb.push_str(s);
        self.sb.push('\n');
    }

    // 💡 C/C++ の関数シグネチャを作る
    fn fn_signature(&self, f: &FnDecl) -> String {
        self.fn_signature_named(&f.name, &f.params)
    }

    // 💡 名前を指定して C/C++ の関数シグネチャを作る
    fn fn_signature_named(&self, name: &str, params: &[String]) -> String {
        let params: Vec<String> = params.iter().map(|p| format!("V {}", p)).collect();
        format!("V {}({})", name, params.join(", "))
    }

    // 💡 メソッド振り分け関数のシグネチャを作る
    fn dispatch_signature(&self) -> &'static str {
        if self.target == "c" {
            "V uniCallMethod(V obj, const char* name, int n, ...)"
        } else {
            "V uniCallMethod(V obj, std::string name, std::initializer_list<V> args)"
        }
    }

    // 💡 クラスメソッドの振り分け関数を出す
    fn dispatch<C: Borrow<ClassDecl>>(&mut self, classes: &[C]) {
        match self.target.as_str() {
            "kotlin" => {
                self.line("fun uniCallMethod(obj: Any?, name: String, vararg args: Any?): Any? {");
                self.indent += 1;
                self.line("when (uniStr(uniGet(obj, \"__class\")) + \".\" + name) {");
                self.indent += 1;
                for c in classes {
                    let c = c.borrow();
                    for m in &c.methods {
                        if m.name == "init" {
                            continue;
                        }
                        let mut call_args = vec!["obj".to_string()];
                        for i in 0..m.params.len() {
                            call_args.push(format!("args[{}]", i));
                        }
                        self.line(&format!(
                            "{} -> return {}({})",
                            quote_go(&format!("{}.{}", c.name, m.name)),
                            format!("{}_{}", c.name, m.name),
                            call_args.join(", ")
                        ));
                    }
                }
                self.line("else -> throw Exception(\"未定義のメソッド: \" + name)");
                self.indent -= 1;
                self.line("}");
                self.indent -= 1;
                self.line("}");
            }
            "swift" => {
                self.line(
                    "func uniCallMethod(_ obj: V, _ name: String, _ args: [V]) throws -> V {",
                );
                self.indent += 1;
                self.line("switch uniStr(uniGet(obj, \"__class\")) + \".\" + name {");
                for c in classes {
                    let c = c.borrow();
                    for m in &c.methods {
                        if m.name == "init" {
                            continue;
                        }
                        let mut call_args = vec!["obj".to_string()];
                        for i in 0..m.params.len() {
                            call_args.push(format!("args[{}]", i));
                        }
                        self.line(&format!(
                            "case {}: return try {}({})",
                            quote_go(&format!("{}.{}", c.name, m.name)),
                            format!("{}_{}", c.name, m.name),
                            call_args.join(", ")
                        ));
                    }
                }
                self.line("default: throw UniThrow(value: \"未定義のメソッド: \" + name)");
                self.line("}");
                self.indent -= 1;
                self.line("}");
            }
            "c" => {
                self.line("V uniCallMethod(V obj, const char* name, int n, ...) {");
                self.indent += 1;
                self.line("V args[16]; va_list ap; va_start(ap, n);");
                self.line("for (int i = 0; i < n && i < 16; i++) args[i] = va_arg(ap, V);");
                self.line("va_end(ap);");
                self.line("char* cls = uniToStr(uniGet(obj, vstr(\"__class\")));");
                for c in classes {
                    let c = c.borrow();
                    for m in &c.methods {
                        if m.name == "init" {
                            continue;
                        }
                        let mut call_args = vec!["obj".to_string()];
                        for i in 0..m.params.len() {
                            call_args.push(format!("args[{}]", i));
                        }
                        self.line(&format!(
                            "if (strcmp(cls, {}) == 0 && strcmp(name, {}) == 0) return {}({});",
                            quote_go(&c.name),
                            quote_go(&m.name),
                            format!("{}_{}", c.name, m.name),
                            call_args.join(", ")
                        ));
                    }
                }
                self.line("uniThrow(vstr(\"未定義のメソッド\")); return vnull();");
                self.indent -= 1;
                self.line("}");
            }
            "cpp" => {
                self.line(
                    "V uniCallMethod(V obj, std::string name, std::initializer_list<V> argsList) {",
                );
                self.indent += 1;
                self.line("std::vector<V> args(argsList);");
                self.line(
                    "std::string key = uniToStr(uniGet(obj, vstr(\"__class\"))) + \".\" + name;",
                );
                for c in classes {
                    let c = c.borrow();
                    for m in &c.methods {
                        if m.name == "init" {
                            continue;
                        }
                        let mut call_args = vec!["obj".to_string()];
                        for i in 0..m.params.len() {
                            call_args.push(format!("args[{}]", i));
                        }
                        self.line(&format!(
                            "if (key == {}) return {}({});",
                            quote_go(&format!("{}.{}", c.name, m.name)),
                            format!("{}_{}", c.name, m.name),
                            call_args.join(", ")
                        ));
                    }
                }
                self.line("throw vstr(\"未定義のメソッド: \" + name);");
                self.indent -= 1;
                self.line("}");
            }
            _ => {}
        }
    }

    // 💡 関数名と引数名から宣言行を作る
    fn fn_header(&self, name: &str, param_names: &[String]) -> String {
        match self.target.as_str() {
            "kotlin" => {
                let params: Vec<String> =
                    param_names.iter().map(|p| format!("{}: Any?", p)).collect();
                format!("fun {}({}): Any? {{", name, params.join(", "))
            }
            "swift" => {
                let params: Vec<String> =
                    param_names.iter().map(|p| format!("_ {}: V", p)).collect();
                format!("func {}({}) throws -> V {{", name, params.join(", "))
            }
            _ => format!("{} {{", self.fn_signature_named(name, param_names)),
        }
    }

    // 💡 通常関数を出す
    fn emit_fn(&mut self, f: &FnDecl) -> Result<(), String> {
        if f.async_ {
            return self.async_fn(f);
        }
        let header = self.fn_header(&f.name, &f.params);
        self.line(&header);
        self.indent += 1;
        for s in &f.body {
            self.stmt(s)?;
        }
        if !lower::ends_with_exit(&f.body) {
            match self.target.as_str() {
                "kotlin" => self.line("return null"),
                "swift" => self.line("return nil"),
                "c" | "cpp" => self.line("return vnull();"),
                _ => {}
            }
        }
        self.indent -= 1;
        self.line("}");
        Ok(())
    }

    // 💡 非同期関数は本体を impl 関数へ分け、呼び出し側は遅延実行タスクを返す
    fn async_fn(&mut self, f: &FnDecl) -> Result<(), String> {
        // 💡 本体は await 時まで実行されず、例外も await 時点で伝播する
        let impl_params: Vec<String> = if self.target == "kotlin" || self.target == "swift" {
            // 💡 引数への代入を許すため可変ローカルへ受け直す
            f.params.iter().map(|p| format!("{}__uni_arg", p)).collect()
        } else {
            f.params.clone()
        };
        let header = self.fn_header(&lower::async_impl_name(&f.name), &impl_params);
        self.line(&header);
        self.indent += 1;
        for p in &f.params {
            match self.target.as_str() {
                "kotlin" => self.line(&format!("var {}: Any? = {}__uni_arg", p, p)),
                "swift" => self.line(&format!("var {}: V = {}__uni_arg", p, p)),
                _ => {}
            }
        }
        for s in &f.body {
            self.stmt(s)?;
        }
        if !lower::ends_with_exit(&f.body) {
            match self.target.as_str() {
                "kotlin" => self.line("return null"),
                "swift" => self.line("return nil"),
                "c" | "cpp" => self.line("return vnull();"),
                _ => {}
            }
        }
        self.indent -= 1;
        self.line("}");
        let joined = f.params.join(", ");
        if self.target == "c" {
            // 💡 C はクロージャがないため引数を保存する thunk を介す
            let call_args: Vec<String> = (0..f.params.len())
                .map(|i| format!("_args[{}]", i))
                .collect();
            self.line(&format!(
                "static V {}__uni_thunk(V* _args, int _n) {{",
                f.name
            ));
            self.indent += 1;
            self.line("(void)_n;");
            self.line(&format!(
                "return {}({});",
                lower::async_impl_name(&f.name),
                call_args.join(", ")
            ));
            self.indent -= 1;
            self.line("}");
        }
        let header = self.fn_header(&f.name, &f.params);
        self.line(&header);
        self.indent += 1;
        match self.target.as_str() {
            "kotlin" => self.line(&format!(
                "return UniTask {{ {}({}) }}",
                lower::async_impl_name(&f.name),
                joined
            )),
            "swift" => self.line(&format!(
                "return UniTask {{ try {}({}) }}",
                lower::async_impl_name(&f.name),
                joined
            )),
            "c" => {
                if f.params.is_empty() {
                    self.line(&format!(
                        "return uniMakeTask({}__uni_thunk, NULL, 0);",
                        f.name
                    ));
                } else {
                    self.line(&format!("V _args[] = {{{}}};", joined));
                    self.line(&format!(
                        "return uniMakeTask({}__uni_thunk, _args, {});",
                        f.name,
                        f.params.len()
                    ));
                }
            }
            "cpp" => self.line(&format!(
                "return uniMakeTask([=]() mutable {{ return {}({}); }});",
                lower::async_impl_name(&f.name),
                joined
            )),
            _ => {}
        }
        self.indent -= 1;
        self.line("}");
        Ok(())
    }

    // 💡 インデントを下げて文の並びを出す
    fn block(&mut self, stmts: &[Node]) -> Result<(), String> {
        self.indent += 1;
        for s in stmts {
            self.stmt(s)?;
        }
        self.indent -= 1;
        Ok(())
    }

    // 💡 C/C++ の文末セミコロン
    fn semi(&self) -> &'static str {
        if self.target == "c" || self.target == "cpp" {
            ";"
        } else {
            ""
        }
    }

    // 💡 文を出す
    fn stmt(&mut self, s: &Node) -> Result<(), String> {
        match s {
            Node::Let { name, val, .. } => {
                let v = self.expr(val)?;
                match self.target.as_str() {
                    "kotlin" => self.line(&format!("var {}: Any? = {}", name, v)),
                    "swift" => self.line(&format!("var {}: V = {}", name, v)),
                    "c" | "cpp" => self.line(&format!("V {} = {};", name, v)),
                    _ => {}
                }
            }
            Node::Assign { target, val } => {
                let v = self.expr(val)?;
                match &**target {
                    Node::Ident(name) => {
                        let semi = self.semi();
                        self.line(&format!("{} = {}{}", name, v, semi));
                    }
                    Node::Index { obj, idx } => {
                        let o = self.expr(obj)?;
                        let iv = self.expr(idx)?;
                        let semi = self.semi();
                        self.line(&format!("uniSet({}, {}, {}){}", o, iv, v, semi));
                    }
                    Node::Member { obj, name } => {
                        let o = self.expr(obj)?;
                        let lit = self.str_lit(name);
                        let semi = self.semi();
                        self.line(&format!("uniSet({}, {}, {}){}", o, lit, v, semi));
                    }
                    _ => return Err("代入先が不正です".to_string()),
                }
            }
            Node::ExprStmt { val } => {
                let v = self.expr(val)?;
                if self.target == "swift" {
                    self.line(&format!("_ = {}", v));
                } else {
                    let semi = self.semi();
                    self.line(&format!("{}{}", v, semi));
                }
            }
            Node::If { cond, then, else_ } => {
                let c = self.expr(cond)?;
                self.line(&format!("if (uniTruthy({})) {{", c));
                self.block(then)?;
                if !else_.is_empty() {
                    self.line("} else {");
                    self.block(else_)?;
                }
                self.line("}");
            }
            Node::While { cond, body } => {
                let c = self.expr(cond)?;
                self.line(&format!("while (uniTruthy({})) {{", c));
                self.block(body)?;
                self.line("}");
            }
            Node::For { var, iter, body } => {
                let iter = self.expr(iter)?;
                self.temp += 1;
                let t = self.temp.to_string();
                match self.target.as_str() {
                    "kotlin" => {
                        self.line(&format!("for (_item{} in uniList({})) {{", t, iter));
                        self.indent += 1;
                        self.line(&format!("var {}: Any? = _item{}", var, t));
                    }
                    "swift" => {
                        self.line(&format!("for _item{} in uniList({}) {{", t, iter));
                        self.indent += 1;
                        self.line(&format!("var {}: V = _item{}", var, t));
                    }
                    "c" => {
                        self.line(&format!("{{ V _iter{} = {};", t, iter));
                        self.indent += 1;
                        self.line(&format!(
                            "for (int _i{} = 0; _i{} < uniListLen(_iter{}); _i{}++) {{",
                            t, t, t, t
                        ));
                        self.indent += 1;
                        self.line(&format!("V {} = uniIndexNum(_iter{}, _i{});", var, t, t));
                    }
                    "cpp" => {
                        self.line(&format!("for (auto _item{} : uniList({})) {{", t, iter));
                        self.indent += 1;
                        self.line(&format!("V {} = _item{};", var, t));
                    }
                    _ => {}
                }
                for st in body {
                    self.stmt(st)?;
                }
                self.indent -= 1;
                self.line("}");
                if self.target == "c" {
                    self.indent -= 1;
                    self.line("}");
                }
            }
            Node::Return { val } => {
                let v = match val {
                    Some(val) => self.expr(val)?,
                    // 💡 Go版で Val が nil の場合は式変換エラーになる
                    None => return Err("変換未対応の式です: <nil>".to_string()),
                };
                let semi = self.semi();
                self.line(&format!("return {}{}", v, semi));
            }
            Node::Break => {
                let semi = self.semi();
                self.line(&format!("break{}", semi));
            }
            Node::Continue => {
                let semi = self.semi();
                self.line(&format!("continue{}", semi));
            }
            Node::Throw(val) => {
                let v = self.expr(val)?;
                match self.target.as_str() {
                    "kotlin" => self.line(&format!("throw Exception(uniStr({}))", v)),
                    "swift" => self.line(&format!("throw UniThrow(value: {})", v)),
                    "c" => self.line(&format!("uniThrow({});", v)),
                    "cpp" => self.line(&format!("throw {};", v)),
                    _ => {}
                }
            }
            Node::Try {
                body,
                catch_var,
                catch,
                finally,
                has_catch,
            } => {
                return self.try_stmt(body, catch_var, catch, finally, *has_catch);
            }
            _ => {
                return Err(format!("変換未対応の構文です: {}", node_type_name(s)));
            }
        }
        Ok(())
    }

    // 💡 try 文を出す
    fn try_stmt(
        &mut self,
        body: &[Node],
        catch_var: &str,
        catch: &[Node],
        finally: &[Node],
        has_catch_flag: bool,
    ) -> Result<(), String> {
        let catch_var = if catch_var.is_empty() { "_e" } else { catch_var };
        let has_catch = has_catch_flag || !catch.is_empty();
        let has_finally = !finally.is_empty();
        match self.target.as_str() {
            "kotlin" => {
                self.line("try {");
                self.block(body)?;
                if has_catch {
                    self.line("} catch (_ex: Exception) {");
                    self.indent += 1;
                    self.line(&format!("var {}: Any? = _ex.message", catch_var));
                    self.indent -= 1;
                    self.block(catch)?;
                }
                if has_finally {
                    self.line("} finally {");
                    self.block(finally)?;
                }
                self.line("}");
            }
            "swift" => {
                if has_finally {
                    self.line("do {");
                    self.indent += 1;
                    self.line("defer {");
                    self.indent += 1;
                    self.block(finally)?;
                    self.indent -= 1;
                    self.line("}");
                }
                self.line("do {");
                self.block(body)?;
                if has_catch {
                    self.line("} catch let _ex as UniThrow {");
                    self.indent += 1;
                    self.line(&format!("var {}: V = _ex.value", catch_var));
                    self.indent -= 1;
                    self.block(catch)?;
                    self.line("} catch {");
                    self.indent += 1;
                    self.line(&format!("var {}: V = \"\\(error)\"", catch_var));
                    self.indent -= 1;
                    self.block(catch)?;
                }
                self.line("}");
                if has_finally {
                    self.indent -= 1;
                    self.line("}");
                }
            }
            "c" => {
                self.line("uniJmpTop++;");
                self.line("if (setjmp(uniJmp[uniJmpTop - 1]) == 0) {");
                self.block(body)?;
                self.indent += 1;
                self.line("uniJmpTop--;");
                self.indent -= 1;
                if has_catch {
                    self.line("} else {");
                    self.indent += 1;
                    self.line(&format!("V {} = uniThrown;", catch_var));
                    self.indent -= 1;
                    self.block(catch)?;
                }
                self.line("}");
                if has_finally {
                    // 💡 C は return/break を跨ぐ finally を保証できない（通常・例外経路では実行）
                    self.line("{");
                    self.block(finally)?;
                    self.line("}");
                }
            }
            "cpp" => {
                self.line("try {");
                self.block(body)?;
                if has_catch {
                    self.line("} catch (V _ex) {");
                    self.indent += 1;
                    self.line(&format!("V {} = _ex;", catch_var));
                    self.indent -= 1;
                    self.block(catch)?;
                } else if has_finally {
                    self.line("} catch (...) {");
                    self.indent += 1;
                    self.block(finally)?;
                    self.line("throw;");
                    self.indent -= 1;
                }
                self.line("}");
                if has_finally {
                    self.line("{");
                    self.block(finally)?;
                    self.line("}");
                }
            }
            _ => {}
        }
        Ok(())
    }

    // 💡 文字列リテラルを作る
    fn str_lit(&self, s: &str) -> String {
        let q = quote_go(s);
        match self.target.as_str() {
            "kotlin" => q.replace('$', "${'$'}"),
            "swift" => q.replace("\\(", "\\\\("),
            "c" | "cpp" => format!("vstr({})", q),
            _ => q,
        }
    }

    // 💡 式を文字列化する
    fn expr(&self, n: &Node) -> Result<String, String> {
        match n {
            Node::Await(val) => {
                let v = self.expr(val)?;
                if self.target == "swift" {
                    Ok(format!("(try uniAwait({}))", v))
                } else {
                    Ok(format!("uniAwait({})", v))
                }
            }
            Node::Num(v) => {
                let mut s = format_float_g(*v);
                if !s.contains('.') && !s.contains('e') {
                    s.push_str(".0");
                }
                if self.target == "c" || self.target == "cpp" {
                    Ok(format!("vnum({})", s))
                } else {
                    Ok(s)
                }
            }
            Node::Str(v) => Ok(self.str_lit(v)),
            Node::Bool(v) => {
                if self.target == "c" || self.target == "cpp" {
                    Ok(format!("vbool({})", v))
                } else {
                    Ok(format!("{}", v))
                }
            }
            Node::Null => {
                if self.target == "c" || self.target == "cpp" {
                    Ok("vnull()".to_string())
                } else if self.target == "swift" {
                    Ok("nil".to_string())
                } else {
                    Ok("null".to_string())
                }
            }
            Node::Ident(name) => Ok(name.clone()),
            Node::List(elems) => {
                let mut parts: Vec<String> = Vec::new();
                for e in elems {
                    parts.push(self.expr(e)?);
                }
                match self.target.as_str() {
                    "kotlin" => Ok(format!("mutableListOf<Any?>({})", parts.join(", "))),
                    "swift" => Ok(format!("UniList([{}])", parts.join(", "))),
                    "c" => {
                        if parts.is_empty() {
                            Ok("vlist(0)".to_string())
                        } else {
                            Ok(format!("vlist({}, {})", parts.len(), parts.join(", ")))
                        }
                    }
                    "cpp" => Ok(format!("vlist({{{}}})", parts.join(", "))),
                    _ => Err(format!("変換未対応の式です: {}", node_type_name(n))),
                }
            }
            Node::Dict { keys, vals } => {
                let mut parts: Vec<String> = Vec::new();
                for (i, k) in keys.iter().enumerate() {
                    let v = self.expr(&vals[i])?;
                    match self.target.as_str() {
                        "kotlin" => parts.push(format!("{} to {}", quote_go(k), v)),
                        "swift" => parts.push(format!("{}: {}", quote_go(k), v)),
                        "c" => parts.push(format!("{}, {}", quote_go(k), v)),
                        "cpp" => parts.push(format!("{{{}, {}}}", quote_go(k), v)),
                        _ => {}
                    }
                }
                match self.target.as_str() {
                    "kotlin" => Ok(format!("mutableMapOf<String, Any?>({})", parts.join(", "))),
                    "swift" => {
                        if parts.is_empty() {
                            Ok("UniDict([:])".to_string())
                        } else {
                            Ok(format!("UniDict([{}])", parts.join(", ")))
                        }
                    }
                    "c" => {
                        if parts.is_empty() {
                            Ok("vdict(0)".to_string())
                        } else {
                            Ok(format!("vdict({}, {})", keys.len(), parts.join(", ")))
                        }
                    }
                    "cpp" => Ok(format!("vdict({{{}}})", parts.join(", "))),
                    _ => Err(format!("変換未対応の式です: {}", node_type_name(n))),
                }
            }
            Node::Index { obj, idx } => {
                let o = self.expr(obj)?;
                let idx = self.expr(idx)?;
                Ok(format!("uniGet({}, {})", o, idx))
            }
            Node::Member { obj, name } => {
                let o = self.expr(obj)?;
                Ok(format!("uniGet({}, {})", o, self.str_lit(name)))
            }
            Node::MethodCall {
                obj, name, args, ..
            } => {
                let o = self.expr(obj)?;
                let mut call_args = vec![o, self.str_lit(name)];
                for a in args {
                    call_args.push(self.expr(a)?);
                }
                Ok(self.call_method_expr(&call_args, args.len() as i64))
            }
            Node::Unary { op, v } => {
                let v = self.expr(v)?;
                if op == "-" {
                    Ok(format!("uniNeg({})", v))
                } else if self.target == "c" || self.target == "cpp" {
                    Ok(format!("vbool(!uniTruthy({}))", v))
                } else {
                    Ok(format!("(!uniTruthy({}))", v))
                }
            }
            Node::Binary { op, l, r } => {
                let l = self.expr(l)?;
                let r = self.expr(r)?;
                if op == "&&" || op == "||" {
                    if self.target == "c" || self.target == "cpp" {
                        return Ok(format!("vbool(uniTruthy({}) {} uniTruthy({}))", l, op, r));
                    }
                    return Ok(format!("(uniTruthy({}) {} uniTruthy({}))", l, op, r));
                }
                let name = match op.as_str() {
                    "+" => "uniAdd",
                    "-" => "uniSub",
                    "*" => "uniMul",
                    "/" => "uniDiv",
                    "%" => "uniMod",
                    "==" => "uniEq",
                    "!=" => "uniNe",
                    "<" => "uniLt",
                    "<=" => "uniLe",
                    ">" => "uniGt",
                    ">=" => "uniGe",
                    _ => "",
                };
                Ok(format!("{}({}, {})", name, l, r))
            }
            Node::Call { name, args, .. } => {
                let mut arg_strs: Vec<String> = Vec::new();
                for a in args {
                    arg_strs.push(self.expr(a)?);
                }
                let joined = arg_strs.join(", ");
                match name.as_str() {
                    "__callMethod" => {
                        Ok(self.call_method_expr(&arg_strs, arg_strs.len() as i64 - 2))
                    }
                    "print" => {
                        let mut arg_strs = arg_strs;
                        let mut joined = joined;
                        if self.async_ && (self.target == "c" || self.target == "cpp") {
                            // 💡 タスクは表示だけ "<task>" へ差し替える
                            arg_strs = arg_strs
                                .iter()
                                .map(|a| format!("uniTaskStr({})", a))
                                .collect();
                            joined = arg_strs.join(", ");
                        }
                        match self.target.as_str() {
                            "kotlin" | "swift" => Ok(format!("uniPrint({})", joined)),
                            "c" => {
                                if arg_strs.is_empty() {
                                    Ok("uniPrint(0)".to_string())
                                } else {
                                    Ok(format!("uniPrint({}, {})", arg_strs.len(), joined))
                                }
                            }
                            "cpp" => Ok(format!("uniPrint({{{}}})", joined)),
                            _ => Err(format!("変換未対応の式です: {}", node_type_name(n))),
                        }
                    }
                    "len" => Ok(format!("uniLen({})", joined)),
                    "range" => Ok(format!("uniRange({})", joined)),
                    "str" => {
                        if self.async_
                            && (self.target == "c" || self.target == "cpp")
                            && !arg_strs.is_empty()
                        {
                            Ok(format!("uniStrV(uniTaskStr({}))", arg_strs[0]))
                        } else {
                            Ok(format!("uniStrV({})", joined))
                        }
                    }
                    "int" => Ok(format!("uniInt({})", joined)),
                    "push" => Ok(format!("uniPush({})", joined)),
                    _ => {
                        if self.target == "swift" {
                            Ok(format!("(try {}({}))", name, joined))
                        } else {
                            Ok(format!("{}({})", name, joined))
                        }
                    }
                }
            }
            _ => Err(format!("変換未対応の式です: {}", node_type_name(n))),
        }
    }

    // 💡 args=[obj, "name", 実引数...] からメソッド呼び出しを作る
    fn call_method_expr(&self, args: &[String], argc: i64) -> String {
        match self.target.as_str() {
            "kotlin" => format!("uniCallMethod({})", args.join(", ")),
            "swift" => {
                let rest = if argc > 0 {
                    format!("[{}]", args[2..].join(", "))
                } else {
                    "[]".to_string()
                };
                format!("(try uniCallMethod({}, {}, {}))", args[0], args[1], rest)
            }
            "c" => {
                // 💡 args[1] は vstr("name") 形式なので文字列リテラルへ戻す
                let name = args[1]
                    .strip_prefix("vstr(")
                    .unwrap_or(&args[1])
                    .strip_suffix(')')
                    .unwrap_or(args[1].strip_prefix("vstr(").unwrap_or(&args[1]));
                let rest = if argc > 0 {
                    format!(", {}", args[2..].join(", "))
                } else {
                    String::new()
                };
                format!("uniCallMethod({}, {}, {}{})", args[0], name, argc, rest)
            }
            "cpp" => {
                let name = args[1]
                    .strip_prefix("vstr(")
                    .unwrap_or(&args[1])
                    .strip_suffix(')')
                    .unwrap_or(args[1].strip_prefix("vstr(").unwrap_or(&args[1]));
                let rest = if argc > 0 {
                    format!("{{{}}}", args[2..].join(", "))
                } else {
                    "{}".to_string()
                };
                format!("uniCallMethod({}, {}, {})", args[0], name, rest)
            }
            _ => String::new(),
        }
    }
}

// 📌 Kotlin/Swift/C/C++ 生成の入口
pub fn generate_gen2(
    prog: &Program,
    target: &str,
    _info: Option<&crate::genruntime::TypedInfo>,
) -> Result<String, String> {
    let classes = lower::effective_classes(prog);
    let async_ = lower::has_async(prog);
    let prog = lower::lower_classes(prog);
    let mut g = Gen2 {
        target: target.to_string(),
        sb: String::new(),
        indent: 0,
        temp: 0,
        async_,
    };
    match target {
        "kotlin" => {
            g.sb.push_str(KOTLIN_PRELUDE);
            g.sb.push_str(crate::checkhelpers::KOTLIN_CHECK_HELPER);
            if async_ {
                g.sb.push_str(KOTLIN_ASYNC_PRELUDE);
            }
        }
        "swift" => {
            g.sb.push_str(SWIFT_PRELUDE);
            g.sb.push_str(crate::checkhelpers::SWIFT_CHECK_HELPER);
            if async_ {
                g.sb.push_str(SWIFT_ASYNC_PRELUDE);
            }
        }
        "c" => {
            g.sb.push_str(C_PRELUDE);
            g.sb.push_str(crate::checkhelpers::C_CHECK_HELPER);
            if async_ {
                g.sb.push_str(C_ASYNC_PRELUDE);
            }
        }
        "cpp" => {
            g.sb.push_str(CPP_PRELUDE);
            g.sb.push_str(crate::checkhelpers::CPP_CHECK_HELPER);
            if async_ {
                g.sb.push_str(CPP_ASYNC_PRELUDE);
            }
        }
        _ => {}
    }
    let mut fns: Vec<&FnDecl> = Vec::new();
    for s in &prog.stmts {
        if let Node::Fn(f) = s {
            fns.push(f);
        }
        if let Node::Let {
            name, global: true, ..
        } = s
        {
            // 💡 静的フィールドはグローバル変数として宣言し、初期化は
            // main 内のクラス定義位置で行う（実行順・トップレベル参照を保つ）
            match target {
                "kotlin" => g.line(&format!("var {}: Any? = null", name)),
                "swift" => g.line(&format!("var {}: V = nil", name)),
                "c" | "cpp" => g.line(&format!("V {};", name)),
                _ => {}
            }
        }
    }
    // 💡 C/C++ は前方宣言で相互再帰に対応する
    if target == "c" || target == "cpp" {
        for f in &fns {
            let sig = g.fn_signature(f);
            g.line(&format!("{};", sig));
            if f.async_ {
                let sig = g.fn_signature_named(&lower::async_impl_name(&f.name), &f.params);
                g.line(&format!("{};", sig));
                if target == "c" {
                    g.line(&format!(
                        "static V {}__uni_thunk(V* _args, int _n);",
                        f.name
                    ));
                }
            }
        }
        if !classes.is_empty() {
            let sig = g.dispatch_signature();
            g.line(&format!("{};", sig));
        }
        g.sb.push('\n');
    }
    for f in &fns {
        g.emit_fn(f)?;
    }
    if !classes.is_empty() {
        g.dispatch(&classes);
    }
    match target {
        "kotlin" => g.line("fun main() {"),
        "swift" => g.line("do {"),
        "c" | "cpp" => g.line("int main() {"),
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
            // 💡 グローバル宣言済みのため初期化代入だけ出す
            let v = g.expr(val)?;
            let semi = g.semi();
            g.line(&format!("{} = {}{}", name, v, semi));
            continue;
        }
        g.stmt(s)?;
    }
    if target == "c" || target == "cpp" {
        g.line("return 0;");
    }
    g.indent -= 1;
    if target == "swift" {
        g.line("} catch let _ex as UniThrow {");
        g.indent += 1;
        g.line("print(\"未捕捉の例外: \" + uniStr(_ex.value))");
        g.indent -= 1;
        g.line("} catch {");
        g.indent += 1;
        g.line("print(\"未捕捉の例外: \\(error)\")");
        g.indent -= 1;
        g.line("}");
    } else {
        g.line("}");
    }
    Ok(g.sb)
}

// 💡 Go版の %T 表記（エラー文言を一致させる）
fn node_type_name(n: &Node) -> &'static str {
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

// 💡 Go の strconv.Quote と同じ文字列リテラルを作る
fn quote_go(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            c if is_print_go(c) => out.push(c),
            '\u{7}' => out.push_str("\\a"),
            '\u{8}' => out.push_str("\\b"),
            '\u{c}' => out.push_str("\\f"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            '\u{b}' => out.push_str("\\v"),
            c if (c as u32) < 0x80 => out.push_str(&format!("\\x{:02x}", c as u32)),
            c if (c as u32) < 0x10000 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push_str(&format!("\\U{:08x}", c as u32)),
        }
    }
    out.push('"');
    out
}

// 💡 Go の unicode.IsPrint 相当（文字・数字・記号・句読点・結合文字・ASCII空白）
fn is_print_go(c: char) -> bool {
    if c == ' ' {
        return true;
    }
    if c.is_ascii() {
        return c.is_ascii_graphic();
    }
    // 💡 空白・書式・私用領域など Go で印字扱いにならない範囲
    match c {
        '\u{00a0}'
        | '\u{00ad}'
        | '\u{061c}'
        | '\u{06dd}'
        | '\u{070f}'
        | '\u{0890}'..='\u{0891}'
        | '\u{08e2}'
        | '\u{1680}'
        | '\u{180e}'
        | '\u{2000}'..='\u{200f}'
        | '\u{2028}'..='\u{202f}'
        | '\u{205f}'
        | '\u{2060}'..='\u{206f}'
        | '\u{3000}'
        | '\u{feff}'
        | '\u{fff0}'..='\u{fffb}'
        | '\u{fffe}'..='\u{ffff}'
        | '\u{e000}'..='\u{f8ff}'
        | '\u{e0001}'
        | '\u{e0020}'..='\u{e007f}'
        | '\u{f0000}'..='\u{10fffd}' => return false,
        _ => {}
    }
    if c.is_alphanumeric() {
        return true;
    }
    if c.is_control() {
        return false;
    }
    // 💡 結合文字・記号・句読点の主な範囲
    matches!(
        c,
        '\u{00a1}'..='\u{00bf}'
            | '\u{00d7}'
            | '\u{00f7}'
            | '\u{02b0}'..='\u{02ff}'
            | '\u{0300}'..='\u{036f}'
            | '\u{0483}'..='\u{0489}'
            | '\u{0591}'..='\u{05bd}'
            | '\u{05bf}'
            | '\u{05c1}'..='\u{05c2}'
            | '\u{05c4}'..='\u{05c7}'
            | '\u{0610}'..='\u{061a}'
            | '\u{064b}'..='\u{065f}'
            | '\u{0670}'
            | '\u{06d6}'..='\u{06dc}'
            | '\u{06df}'..='\u{06e4}'
            | '\u{06e7}'..='\u{06e8}'
            | '\u{06ea}'..='\u{06ed}'
            | '\u{1ab0}'..='\u{1aff}'
            | '\u{1d100}'..='\u{1d1ff}'
            | '\u{1dc0}'..='\u{1dff}'
            | '\u{2010}'..='\u{2027}'
            | '\u{2030}'..='\u{205e}'
            | '\u{20a0}'..='\u{20bf}'
            | '\u{20d0}'..='\u{20ff}'
            | '\u{2100}'..='\u{214f}'
            | '\u{2190}'..='\u{21ff}'
            | '\u{2200}'..='\u{22ff}'
            | '\u{2300}'..='\u{243f}'
            | '\u{2460}'..='\u{24ff}'
            | '\u{2500}'..='\u{27bf}'
            | '\u{27f0}'..='\u{27ff}'
            | '\u{2800}'..='\u{28ff}'
            | '\u{2900}'..='\u{297f}'
            | '\u{2a00}'..='\u{2aff}'
            | '\u{2b00}'..='\u{2bff}'
            | '\u{2e00}'..='\u{2e7f}'
            | '\u{3001}'..='\u{303f}'
            | '\u{30a0}'..='\u{30ff}'
            | '\u{3200}'..='\u{32ff}'
            | '\u{fe00}'..='\u{fe0f}'
            | '\u{fe10}'..='\u{fe1f}'
            | '\u{fe20}'..='\u{fe2f}'
            | '\u{fe30}'..='\u{fe4f}'
            | '\u{fe50}'..='\u{fe6f}'
            | '\u{ff01}'..='\u{ff65}'
            | '\u{ffe0}'..='\u{ffe6}'
            | '\u{fffc}'..='\u{fffd}'
            | '\u{1f000}'..='\u{1faff}'
            | '\u{e0100}'..='\u{e01ef}'
    )
}

// 💡 Go の strconv.FormatFloat(v, 'g', -1, 64) と同じ表記を作る
fn format_float_g(v: f64) -> String {
    if v.is_nan() {
        return "NaN".to_string();
    }
    if v.is_infinite() {
        return if v > 0.0 { "+Inf" } else { "-Inf" }.to_string();
    }
    if v == 0.0 {
        return if v.is_sign_negative() { "-0" } else { "0" }.to_string();
    }
    // 💡 Rust の最短指数表記から有効数字と指数を取り出す
    let exp_form = format!("{:e}", v.abs());
    let (mantissa, exp_str) = exp_form.split_once('e').unwrap();
    let exp: i32 = exp_str.parse().unwrap();
    let digits: String = mantissa.chars().filter(|c| *c != '.').collect();
    let digits = digits.trim_end_matches('0');
    let digits = if digits.is_empty() { "0" } else { digits };
    let nd = digits.len() as i32;
    let dp = exp + 1;
    let mut out = String::new();
    if v < 0.0 {
        out.push('-');
    }
    if exp < -4 || exp >= 6 {
        // 💡 指数表記（指数は符号付き2桁以上）
        out.push_str(&digits[..1]);
        if nd > 1 {
            out.push('.');
            out.push_str(&digits[1..]);
        }
        out.push('e');
        out.push(if exp < 0 { '-' } else { '+' });
        out.push_str(&format!("{:02}", exp.abs()));
    } else if dp <= 0 {
        // 💡 0.000ddd 形式
        out.push_str("0.");
        out.push_str(&"0".repeat((-dp) as usize));
        out.push_str(digits);
    } else if dp >= nd {
        // 💡 ddd000 形式
        out.push_str(digits);
        out.push_str(&"0".repeat((dp - nd) as usize));
    } else {
        // 💡 ddd.ddd 形式
        out.push_str(&digits[..dp as usize]);
        out.push('.');
        out.push_str(&digits[dp as usize..]);
    }
    out
}

// 📌 Kotlin/Swift/C/C++ 生成コード用タスク（遅延実行・結果キャッシュ・例外は await 時）
// 💡 Kotlin 用非同期ランタイム（Go版そのまま）
const KOTLIN_ASYNC_PRELUDE: &str = r#"class UniTask(private val run: () -> Any?) {
    private var done = false
    private var running = false
    private var value: Any? = null
    private var error: Exception? = null
    fun await(): Any? {
        if (!done) {
            if (running) throw Exception("タスクの再帰的な await はできません")
            running = true
            try { value = run() } catch (e: Exception) { error = e }
            running = false
            done = true
        }
        error?.let { throw it }
        return value
    }
    override fun toString(): String = "<task>"
}
fun uniAwait(v: Any?): Any? = if (v is UniTask) v.await() else v

"#;
// 💡 Swift 用非同期ランタイム（Go版そのまま）
const SWIFT_ASYNC_PRELUDE: &str = r#"final class UniTask: CustomStringConvertible {
    private let run: () throws -> V
    private var done = false
    private var running = false
    private var value: V = nil
    private var error: Error? = nil
    init(_ run: @escaping () throws -> V) { self.run = run }
    var description: String { return "<task>" }
    func await() throws -> V {
        if !done {
            if running { throw UniThrow(value: "タスクの再帰的な await はできません") }
            running = true
            do { value = try run() } catch { self.error = error }
            running = false
            done = true
        }
        if let e = error { throw e }
        return value
    }
}
func uniAwait(_ v: V) throws -> V {
    if let t = v as? UniTask { return try t.await() }
    return v
}

"#;
// 💡 C++ 用非同期ランタイム（Go版そのまま）
const CPP_ASYNC_PRELUDE: &str = r#"#include <exception>
#include <functional>
#include <map>
struct UniTaskState {
    std::function<V()> run;
    bool done = false;
    bool running = false;
    V val;
    std::exception_ptr err = nullptr;
};
static std::map<long long, std::shared_ptr<UniTaskState>>& uniTasks() {
    static std::map<long long, std::shared_ptr<UniTaskState>> m;
    return m;
}
static bool uniIsTask(const V& v) {
    if (v.t != 5 || !v.map) return false;
    bool magic = false, id = false;
    for (auto& kv : *v.map) {
        if (kv.first == "__uni_task_magic" && uniToStr(kv.second) == "uni-task") magic = true;
        if (kv.first == "__uni_task") id = true;
    }
    return magic && id;
}
static V uniTaskStr(const V& v) { return uniIsTask(v) ? vstr("<task>") : v; }
static V uniMakeTask(std::function<V()> run) {
    static long long next = 1;
    auto st = std::make_shared<UniTaskState>();
    st->run = run;
    long long id = next++;
    uniTasks()[id] = st;
    return vdict({{"__uni_task", vnum((double)id)}, {"__uni_task_magic", vstr("uni-task")}});
}
static V uniAwait(const V& v) {
    if (!uniIsTask(v)) return v;
    long long id = 0;
    for (auto& kv : *v.map) if (kv.first == "__uni_task") id = (long long)uniNum(kv.second);
    auto it = uniTasks().find(id);
    if (it == uniTasks().end()) return v;
    auto st = it->second;
    if (!st->done) {
        if (st->running) throw vstr("タスクの再帰的な await はできません");
        st->running = true;
        try { st->val = st->run(); } catch (...) { st->err = std::current_exception(); }
        st->running = false;
        st->done = true;
    }
    if (st->err) std::rethrow_exception(st->err);
    return st->val;
}

"#;
// 💡 C 用非同期ランタイム（Go版そのまま）
const C_ASYNC_PRELUDE: &str = r#"typedef V (*UniTaskRun)(V* args, int n);
typedef struct UniTaskState {
    UniTaskRun run; V* args; int n;
    int done; int running; int hasErr;
    V val; V err;
} UniTaskState;
static UniTaskState** uniTasks = NULL;
static int uniTaskCount = 0;
static int uniTaskCap = 0;
static V uniMakeTask(UniTaskRun run, V* args, int n) {
    UniTaskState* st = (UniTaskState*)calloc(1, sizeof(UniTaskState));
    st->run = run;
    st->n = n;
    if (n > 0) {
        st->args = (V*)malloc(sizeof(V) * n);
        for (int i = 0; i < n; i++) st->args[i] = args[i];
    }
    if (uniTaskCount >= uniTaskCap) {
        uniTaskCap = uniTaskCap > 0 ? uniTaskCap * 2 : 16;
        uniTasks = (UniTaskState**)realloc(uniTasks, sizeof(UniTaskState*) * uniTaskCap);
    }
    int id = uniTaskCount++;
    uniTasks[id] = st;
    V v = vmake(6);
    v.p->len = id;
    return v;
}
static int uniIsTask(V v) { return v.p->t == 6; }
static V uniTaskStr(V v) { return uniIsTask(v) ? vstr("<task>") : v; }
static V uniAwait(V v) {
    if (!uniIsTask(v)) return v;
    UniTaskState* st = uniTasks[v.p->len];
    if (st->done) {
        if (st->hasErr) uniThrow(st->err);
        return st->val;
    }
    if (st->running) uniThrow(vstr("タスクの再帰的な await はできません"));
    st->running = 1;
    uniJmpTop++;
    if (setjmp(uniJmp[uniJmpTop - 1]) == 0) {
        st->val = st->run(st->args, st->n);
        uniJmpTop--;
        st->running = 0;
        st->done = 1;
        return st->val;
    } else {
        st->err = uniThrown;
        st->hasErr = 1;
        st->running = 0;
        st->done = 1;
        uniThrow(st->err);
        return vnull();
    }
}

"#;
