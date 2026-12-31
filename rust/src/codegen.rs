// 📌 各言語へのコード生成
use crate::ast::{ClassDecl, FnDecl, Node, Program};
use crate::lower::{
    check_async_init, check_native_class_features, check_try_body, class_fields,
    effective_classes, ends_with_exit, ends_with_return, has_async, lower_classes,
};
use crate::prelude::GO_PRELUDE;
use std::rc::Rc;

struct Gen {
    target: String,
    sb: String,
    indent: usize,
}

impl Gen {
    // 💡 現在のインデントで1行出力する
    fn line(&mut self, s: &str) {
        self.sb.push_str(&"    ".repeat(self.indent));
        self.sb.push_str(s);
        self.sb.push('\n');
    }
}

// 💡 プログラムを指定ターゲットへ変換する
pub fn generate(prog: &Program, target: &str) -> Result<String, String> {
    // 💡 非同期は全ターゲットでタスク型へ lowering する。
    // 💡 async な init だけは意味を統一できないため明示エラーにする。
    match target {
        "ruby" | "php" | "rust" | "java" | "csharp" | "kotlin" | "swift" | "c" | "cpp" => {
            check_async_init(prog, target)?;
        }
        _ => {}
    }
    let mut g = Gen {
        target: target.to_string(),
        sb: String::new(),
        indent: 0,
    };
    match target {
        "python" | "javascript" | "typescript" | "ruby" | "php" => {
            // 💡 ネイティブクラス生成で未対応の静的/private/多重継承は明示エラー
            check_native_class_features(prog, target)?;
            if target == "php" {
                g.line("<?php");
            }
            // 💡 Ruby/PHP は遅延実行タスクのヘルパーを同梱する
            if has_async(prog) && target == "ruby" {
                g.sb.push_str(RUBY_ASYNC_PRELUDE);
            }
            if has_async(prog) && target == "php" {
                g.sb.push_str(PHP_ASYNC_PRELUDE);
            }
            if has_async(prog)
                && (target == "python" || target == "javascript" || target == "typescript")
            {
                // 💡 トップレベル await のため本体を async 関数で包む
                if target == "python" {
                    g.line("import asyncio");
                }
                for s in &prog.stmts {
                    if matches!(s, Node::Fn(_) | Node::Class(_)) {
                        g.stmt(s)?;
                    }
                }
                if target == "python" {
                    g.line("async def __uni_main():");
                } else {
                    g.line("(async () => {");
                }
                g.indent += 1;
                let mut has_body = false;
                for s in &prog.stmts {
                    if matches!(s, Node::Fn(_) | Node::Class(_)) {
                        continue;
                    }
                    has_body = true;
                    g.stmt(s)?;
                }
                if !has_body && target == "python" {
                    g.line("pass");
                }
                g.indent -= 1;
                if target == "python" {
                    g.line("asyncio.run(__uni_main())");
                } else {
                    g.line("})();");
                }
                return Ok(g.sb);
            }
            for s in &prog.stmts {
                g.stmt(s)?;
            }
        }
        "go" => {
            check_try_body(prog, target)?;
            let classes = effective_classes(prog);
            let prog = lower_classes(prog);
            g.sb.push_str(GO_PRELUDE);
            if !classes.is_empty() {
                g.sb.push_str(&go_dispatch(&classes));
            }
            let mut fns: Vec<Rc<FnDecl>> = Vec::new();
            for s in &prog.stmts {
                if let Node::Fn(f) = s {
                    fns.push(f.clone());
                }
                // 💡 静的フィールドはパッケージ変数として出す
                if let Node::Let { global: true, .. } = s {
                    g.stmt(s)?;
                }
            }
            for f in &fns {
                g.fn_stmt(f)?;
            }
            g.line("func main() {");
            g.indent += 1;
            for s in &prog.stmts {
                if matches!(s, Node::Fn(_)) {
                    continue;
                }
                if let Node::Let { global: true, .. } = s {
                    continue;
                }
                g.stmt(s)?;
            }
            g.indent -= 1;
            g.line("}");
        }
        "rust" | "java" | "csharp" => {
            return crate::typed::generate_typed(prog, target);
        }
        "kotlin" | "swift" | "c" | "cpp" => {
            return crate::gen2::generate_gen2(prog, target);
        }
        _ => {
            return Err(format!("未対応の変換先です: {}", target));
        }
    }
    Ok(g.sb)
}

impl Gen {
    // 💡 識別子をターゲット表記へ変換する
    fn ident(&self, name: &str) -> String {
        if name == "this" {
            match self.target.as_str() {
                "python" | "ruby" => return "self".to_string(),
                "php" => return "$this".to_string(),
                _ => return "this".to_string(),
            }
        }
        if self.target == "php" {
            return format!("${}", name);
        }
        name.to_string()
    }
}

// 💡 goDispatch は lowering したクラスのメソッドディスパッチを生成する
fn go_dispatch(classes: &[Rc<ClassDecl>]) -> String {
    let mut sb = String::new();
    sb.push_str("func uniCallMethod(obj any, name string, args ...any) any {\n");
    sb.push_str("    m, _ := obj.(map[string]any)\n");
    sb.push_str("    switch fmt.Sprintf(\"%v.%s\", m[\"__class\"], name) {\n");
    for c in classes {
        for m in &c.methods {
            if m.name == "init" {
                continue;
            }
            let mut call_args = vec!["obj".to_string()];
            for i in 0..m.params.len() {
                call_args.push(format!("args[{}]", i));
            }
            sb.push_str(&format!(
                "    case {}:\n        return {}({})\n",
                quote(&format!("{}.{}", c.name, m.name)),
                format!("{}_{}", c.name, m.name),
                call_args.join(", ")
            ));
        }
    }
    sb.push_str("    }\n    panic(\"未定義のメソッド: \" + name)\n}\n\n");
    sb
}

// 💡 Go版の %T 表記を再現する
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
    }
}

// 💡 Go の strconv.Quote を再現する
fn quote(s: &str) -> String {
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
            _ if is_print(c) => out.push(c),
            _ if (c as u32) < 0x80 => {
                out.push_str(&format!("\\x{:02x}", c as u32));
            }
            _ if (c as u32) < 0x10000 => {
                out.push_str(&format!("\\u{:04x}", c as u32));
            }
            _ => {
                out.push_str(&format!("\\U{:08x}", c as u32));
            }
        }
    }
    out.push('"');
    out
}

// 💡 Go の unicode.IsPrint の近似（std のみのため書式文字等を明示除外する）
fn is_print(c: char) -> bool {
    if c == ' ' {
        return true;
    }
    if c.is_control() || c.is_whitespace() {
        return false;
    }
    !matches!(
        c,
        '\u{ad}'
            | '\u{61c}'
            | '\u{180e}'
            | '\u{200b}'..='\u{200f}'
            | '\u{202a}'..='\u{202e}'
            | '\u{2060}'..='\u{2064}'
            | '\u{2066}'..='\u{206f}'
            | '\u{feff}'
            | '\u{fff0}'..='\u{ffff}'
            | '\u{e000}'..='\u{f8ff}'
            | '\u{f0000}'..='\u{ffffd}'
            | '\u{100000}'..='\u{10fffd}'
    )
}

// 💡 Go の strconv.FormatFloat(v, 'g', -1, 64) を再現する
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
    // 💡 Rust の最短指数表記から仮数数字と10進指数を取り出す
    let s = format!("{:e}", v);
    let (mantissa, exp_str) = s.split_once('e').unwrap();
    let exp: i32 = exp_str.parse().unwrap();
    let sign = if mantissa.starts_with('-') { "-" } else { "" };
    let digits: String = mantissa
        .trim_start_matches('-')
        .chars()
        .filter(|c| *c != '.')
        .collect();
    let digits = digits.trim_end_matches('0');
    let digits = if digits.is_empty() { "0" } else { digits };
    // 💡 最短精度では指数が -4 未満または 6 以上で指数表記になる
    if exp < -4 || exp >= 6 {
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
        return out;
    }
    // 💡 小数点位置（先頭数字の左からの桁数）
    let dp = exp + 1;
    let mut out = String::new();
    out.push_str(sign);
    if dp <= 0 {
        out.push_str("0.");
        out.push_str(&"0".repeat((-dp) as usize));
        out.push_str(digits);
    } else if (dp as usize) >= digits.len() {
        out.push_str(digits);
        out.push_str(&"0".repeat(dp as usize - digits.len()));
    } else {
        out.push_str(&digits[..dp as usize]);
        out.push('.');
        out.push_str(&digits[dp as usize..]);
    }
    out
}

impl Gen {
    // 💡 インデントを1段下げて文列を出力する
    fn block(&mut self, stmts: &[Node]) -> Result<(), String> {
        self.indent += 1;
        for s in stmts {
            self.stmt(s)?;
        }
        self.indent -= 1;
        Ok(())
    }

    // 💡 文を1つ出力する
    fn stmt(&mut self, s: &Node) -> Result<(), String> {
        match s {
            Node::Let { name, val, .. } => {
                let v = self.expr(val)?;
                match self.target.as_str() {
                    "javascript" => self.line(&format!("let {} = {};", name, v)),
                    "typescript" => self.line(&format!("let {}: any = {};", name, v)),
                    "go" => self.line(&format!("var {} any = {}", name, v)),
                    "php" => self.line(&format!("${} = {};", name, v)),
                    _ => self.line(&format!("{} = {}", name, v)),
                }
            }
            Node::Assign { target, val } => {
                let v = self.expr(val)?;
                if self.target == "go" {
                    if let Node::Index { obj, idx } = target.as_ref() {
                        let o = self.expr(obj)?;
                        let iv = self.expr(idx)?;
                        self.line(&format!("uniSetIndex({}, {}, {})", o, iv, v));
                        return Ok(());
                    }
                }
                if self.target == "ruby" {
                    if let Node::Member { obj, name } = target.as_ref() {
                        if let Node::Ident(id) = obj.as_ref() {
                            if id == "this" {
                                self.line(&format!("@{} = {}", name, v));
                                return Ok(());
                            }
                        }
                    }
                }
                let t = self.expr(target)?;
                let semi = if matches!(self.target.as_str(), "javascript" | "typescript" | "php") {
                    ";"
                } else {
                    ""
                };
                self.line(&format!("{} = {}{}", t, v, semi));
            }
            Node::ExprStmt { val } => {
                let v = self.expr(val)?;
                let semi = if matches!(self.target.as_str(), "javascript" | "typescript" | "php") {
                    ";"
                } else {
                    ""
                };
                self.line(&format!("{}{}", v, semi));
            }
            Node::If { cond, then, else_ } => {
                let c = self.expr(cond)?;
                match self.target.as_str() {
                    "python" => {
                        self.line(&format!("if {}:", c));
                        self.block(then)?;
                        if !else_.is_empty() {
                            self.line("else:");
                            return self.block(else_);
                        }
                    }
                    "ruby" => {
                        self.line(&format!("if {}", c));
                        self.block(then)?;
                        if !else_.is_empty() {
                            self.line("else");
                            self.block(else_)?;
                        }
                        self.line("end");
                    }
                    _ => {
                        let cond = if self.target == "go" {
                            format!("uniTruthy({})", c)
                        } else {
                            c
                        };
                        self.line(&format!("if ({}) {{", cond));
                        self.block(then)?;
                        if !else_.is_empty() {
                            self.line("} else {");
                            self.block(else_)?;
                        }
                        self.line("}");
                    }
                }
            }
            Node::While { cond, body } => {
                let c = self.expr(cond)?;
                match self.target.as_str() {
                    "python" => {
                        self.line(&format!("while {}:", c));
                        return self.block(body);
                    }
                    "ruby" => {
                        self.line(&format!("while {}", c));
                        self.block(body)?;
                        self.line("end");
                    }
                    "go" => {
                        self.line(&format!("for uniTruthy({}) {{", c));
                        self.block(body)?;
                        self.line("}");
                    }
                    _ => {
                        self.line(&format!("while ({}) {{", c));
                        self.block(body)?;
                        self.line("}");
                    }
                }
            }
            Node::For { var, iter, body } => {
                let iter = self.expr(iter)?;
                match self.target.as_str() {
                    "python" => {
                        self.line(&format!("for {} in {}:", var, iter));
                        return self.block(body);
                    }
                    "ruby" => {
                        self.line(&format!("for {} in {}", var, iter));
                        self.block(body)?;
                        self.line("end");
                    }
                    "php" => {
                        self.line(&format!("foreach ({} as ${}) {{", iter, var));
                        self.block(body)?;
                        self.line("}");
                    }
                    "go" => {
                        self.line(&format!("for _, {} := range uniList({}) {{", var, iter));
                        self.block(body)?;
                        self.line("}");
                    }
                    _ => {
                        let kw = "let";
                        self.line(&format!("for ({} {} of {}) {{", kw, var, iter));
                        self.block(body)?;
                        self.line("}");
                    }
                }
            }
            Node::Fn(f) => {
                return self.fn_stmt(f);
            }
            Node::Return { val } => {
                // 💡 値なし return は Go版で Null として扱われる
                let v = match val {
                    Some(val) => self.expr(val)?,
                    None => self.expr(&Node::Null)?,
                };
                let semi = if !matches!(self.target.as_str(), "python" | "ruby" | "go") {
                    ";"
                } else {
                    ""
                };
                self.line(&format!("return {}{}", v, semi));
            }
            Node::Break => {
                let semi = if matches!(self.target.as_str(), "javascript" | "typescript" | "php") {
                    ";"
                } else {
                    ""
                };
                self.line(&format!("break{}", semi));
            }
            Node::Continue => {
                if self.target == "ruby" {
                    self.line("next");
                } else {
                    let semi =
                        if matches!(self.target.as_str(), "javascript" | "typescript" | "php") {
                            ";"
                        } else {
                            ""
                        };
                    self.line(&format!("continue{}", semi));
                }
            }
            Node::Class(c) => {
                return self.class_stmt(c);
            }
            Node::Throw(val) => {
                let v = self.expr(val)?;
                match self.target.as_str() {
                    "python" => self.line(&format!("raise Exception({})", v)),
                    "ruby" => self.line(&format!("raise {}", v)),
                    "php" => self.line(&format!("throw new Exception({});", v)),
                    "go" => self.line(&format!("panic({})", v)),
                    _ => self.line(&format!("throw {};", v)),
                }
            }
            Node::Try {
                body,
                catch_var,
                catch,
            } => {
                return self.try_stmt(body, catch_var, catch);
            }
            _ => {
                return Err(format!("変換未対応の構文です: {}", node_type_name(s)));
            }
        }
        Ok(())
    }

    // 💡 関数定義を出力する
    fn fn_stmt(&mut self, n: &FnDecl) -> Result<(), String> {
        match self.target.as_str() {
            "python" => {
                let prefix = if n.async_ { "async def " } else { "def " };
                self.line(&format!(
                    "{}{}({}):",
                    prefix,
                    n.name,
                    n.params.join(", ")
                ));
                if n.body.is_empty() {
                    self.indent += 1;
                    self.line("pass");
                    self.indent -= 1;
                    return Ok(());
                }
                return self.block(&n.body);
            }
            "ruby" => {
                self.line(&format!("def {}({})", n.name, n.params.join(", ")));
                if n.async_ {
                    self.ruby_async_body(&n.body)?;
                } else {
                    self.block(&n.body)?;
                }
                self.line("end");
            }
            "php" => {
                let params: Vec<String> = n.params.iter().map(|p| format!("${}", p)).collect();
                self.line(&format!(
                    "function {}({}) {{",
                    n.name,
                    params.join(", ")
                ));
                if n.async_ {
                    self.php_async_body(&n.params, &n.body)?;
                } else {
                    self.block(&n.body)?;
                }
                self.line("}");
            }
            "go" => {
                let params: Vec<String> =
                    n.params.iter().map(|p| format!("{} any", p)).collect();
                if n.async_ {
                    // 💡 async は chan any を返す goroutine へ lowering する
                    self.line(&format!(
                        "func {}({}) chan any {{",
                        n.name,
                        params.join(", ")
                    ));
                    self.indent += 1;
                    self.line("_ch := make(chan any, 1)");
                    self.line("go func() { _ch <- func() any {");
                    self.indent += 1;
                    self.block(&n.body)?;
                    if !ends_with_return(&n.body) {
                        self.line("return nil");
                    }
                    self.indent -= 1;
                    self.line("}() }()");
                    self.line("return _ch");
                    self.indent -= 1;
                    self.line("}");
                    return Ok(());
                }
                self.line(&format!(
                    "func {}({}) any {{",
                    n.name,
                    params.join(", ")
                ));
                self.block(&n.body)?;
                if !ends_with_return(&n.body) {
                    self.line("    return nil");
                }
                self.line("}");
            }
            "typescript" => {
                let params: Vec<String> =
                    n.params.iter().map(|p| format!("{}: any", p)).collect();
                let tp = if n.type_params.is_empty() {
                    String::new()
                } else {
                    format!("<{}>", n.type_params.join(", "))
                };
                let prefix = if n.async_ {
                    "async function "
                } else {
                    "function "
                };
                self.line(&format!(
                    "{}{}{}({}): any {{",
                    prefix,
                    n.name,
                    tp,
                    params.join(", ")
                ));
                self.block(&n.body)?;
                self.line("}");
            }
            _ => {
                let prefix = if n.async_ {
                    "async function "
                } else {
                    "function "
                };
                self.line(&format!(
                    "{}{}({}) {{",
                    prefix,
                    n.name,
                    n.params.join(", ")
                ));
                self.block(&n.body)?;
                self.line("}");
            }
        }
        Ok(())
    }

    // 💡 rubyAsyncBody は async 本体を遅延実行 lambda に包んでタスクを返す。
    // 💡 lambda 内の return は lambda 自体から戻るため意味が一致する。
    fn ruby_async_body(&mut self, body: &[Node]) -> Result<(), String> {
        self.indent += 1;
        self.line("return UniTask.new(-> {");
        self.indent += 1;
        for s in body {
            self.stmt(s)?;
        }
        if !ends_with_exit(body) {
            self.line("nil");
        }
        self.indent -= 1;
        self.line("})");
        self.indent -= 1;
        Ok(())
    }

    // 💡 phpAsyncBody は async 本体を遅延実行クロージャに包んでタスクを返す。
    // 💡 引数は use で取り込み、メソッドでは $this が自動で束縛される。
    fn php_async_body(&mut self, params: &[String], body: &[Node]) -> Result<(), String> {
        let use_clause = if params.is_empty() {
            String::new()
        } else {
            let captured: Vec<String> = params.iter().map(|p| format!("${}", p)).collect();
            format!(" use ({})", captured.join(", "))
        };
        self.indent += 1;
        self.line(&format!(
            "return new UniTask(function(){} {{",
            use_clause
        ));
        self.indent += 1;
        for s in body {
            self.stmt(s)?;
        }
        self.indent -= 1;
        self.line("});");
        self.indent -= 1;
        Ok(())
    }
}

// 📌 Ruby/PHP 生成コード用タスク（遅延実行・結果キャッシュ・例外は await 時）
const RUBY_ASYNC_PRELUDE: &str = r#"class UniTask
    def initialize(fn)
        @fn = fn
        @done = false
        @running = false
        @val = nil
        @err = nil
    end
    def await
        if !@done
            raise "タスクの再帰的な await はできません" if @running
            @running = true
            begin
                @val = @fn.call
            rescue => e
                @err = e
            end
            @running = false
            @done = true
        end
        raise @err if @err
        @val
    end
    def to_s
        "<task>"
    end
end
def uni_await(v)
    v.is_a?(UniTask) ? v.await : v
end

"#;

const PHP_ASYNC_PRELUDE: &str = r#"class UniTask {
    private $fn;
    private $done = false;
    private $running = false;
    private $val = null;
    private $err = null;
    public function __construct($fn) { $this->fn = $fn; }
    public function await() {
        if (!$this->done) {
            if ($this->running) { throw new Exception("タスクの再帰的な await はできません"); }
            $this->running = true;
            try { $this->val = ($this->fn)(); } catch (Throwable $e) { $this->err = $e; }
            $this->running = false;
            $this->done = true;
        }
        if ($this->err !== null) { throw $this->err; }
        return $this->val;
    }
    public function __toString() { return "<task>"; }
}
function uni_await($v) { return $v instanceof UniTask ? $v->await() : $v; }

"#;

impl Gen {
    // 💡 クラス定義を出力する
    fn class_stmt(&mut self, n: &ClassDecl) -> Result<(), String> {
        let fields = class_fields(n);
        match self.target.as_str() {
            "python" => {
                let parent = if n.parent.is_empty() {
                    String::new()
                } else {
                    format!("({})", n.parent)
                };
                self.line(&format!("class {}{}:", n.name, parent));
                self.indent += 1;
                if n.methods.is_empty() {
                    self.line("pass");
                }
                for m in &n.methods {
                    let name = if m.name == "init" {
                        "__init__"
                    } else {
                        &m.name
                    };
                    let mut params = vec!["self".to_string()];
                    params.extend(m.params.iter().cloned());
                    let prefix = if m.async_ { "async def " } else { "def " };
                    self.line(&format!("{}{}({}):", prefix, name, params.join(", ")));
                    if m.body.is_empty() {
                        self.indent += 1;
                        self.line("pass");
                        self.indent -= 1;
                    } else {
                        self.block(&m.body)?;
                    }
                }
                self.indent -= 1;
            }
            "javascript" | "typescript" => {
                let ext = if n.parent.is_empty() {
                    String::new()
                } else {
                    format!(" extends {}", n.parent)
                };
                let tp = if self.target == "typescript" && !n.type_params.is_empty() {
                    format!("<{}>", n.type_params.join(", "))
                } else {
                    String::new()
                };
                self.line(&format!("class {}{}{} {{", n.name, tp, ext));
                self.indent += 1;
                for m in &n.methods {
                    let name = if m.name == "init" {
                        "constructor"
                    } else {
                        &m.name
                    };
                    let params: Vec<String> = if self.target == "typescript" {
                        m.params.iter().map(|p| format!("{}: any", p)).collect()
                    } else {
                        m.params.clone()
                    };
                    let prefix = if m.async_ && name != "constructor" {
                        "async "
                    } else {
                        ""
                    };
                    self.line(&format!("{}{}({}) {{", prefix, name, params.join(", ")));
                    self.block(&m.body)?;
                    self.line("}");
                }
                self.indent -= 1;
                self.line("}");
            }
            "ruby" => {
                let parent = if n.parent.is_empty() {
                    String::new()
                } else {
                    format!(" < {}", n.parent)
                };
                self.line(&format!("class {}{}", n.name, parent));
                self.indent += 1;
                if !fields.is_empty() {
                    let attrs: Vec<String> =
                        fields.iter().map(|f| format!(":{}", f)).collect();
                    self.line(&format!("attr_accessor {}", attrs.join(", ")));
                }
                for m in &n.methods {
                    let name = if m.name == "init" {
                        "initialize"
                    } else {
                        &m.name
                    };
                    self.line(&format!("def {}({})", name, m.params.join(", ")));
                    if m.async_ {
                        self.ruby_async_body(&m.body)?;
                    } else {
                        self.block(&m.body)?;
                    }
                    self.line("end");
                }
                self.indent -= 1;
                self.line("end");
            }
            "php" => {
                let ext = if n.parent.is_empty() {
                    String::new()
                } else {
                    format!(" extends {}", n.parent)
                };
                self.line(&format!("class {}{} {{", n.name, ext));
                self.indent += 1;
                for f in &fields {
                    self.line(&format!("public ${};", f));
                }
                for m in &n.methods {
                    let name = if m.name == "init" {
                        "__construct"
                    } else {
                        &m.name
                    };
                    let params: Vec<String> =
                        m.params.iter().map(|p| format!("${}", p)).collect();
                    self.line(&format!(
                        "public function {}({}) {{",
                        name,
                        params.join(", ")
                    ));
                    if m.async_ {
                        self.php_async_body(&m.params, &m.body)?;
                    } else {
                        self.block(&m.body)?;
                    }
                    self.line("}");
                }
                self.indent -= 1;
                self.line("}");
            }
            _ => {
                return Err(format!("{}変換ではクラスは未対応です", self.target));
            }
        }
        Ok(())
    }

    // 💡 try/catch を出力する
    fn try_stmt(
        &mut self,
        body: &[Node],
        catch_var: &str,
        catch: &[Node],
    ) -> Result<(), String> {
        let catch_var = if catch_var.is_empty() {
            "_e"
        } else {
            catch_var
        };
        match self.target.as_str() {
            "python" => {
                self.line("try:");
                self.block(body)?;
                self.line("except Exception as _ex:");
                self.indent += 1;
                self.line(&format!(
                    "{} = _ex.args[0] if _ex.args else str(_ex)",
                    catch_var
                ));
                self.indent -= 1;
                return self.block(catch);
            }
            "ruby" => {
                self.line("begin");
                self.block(body)?;
                self.line("rescue => _ex");
                self.indent += 1;
                self.line(&format!("{} = _ex.message", catch_var));
                self.indent -= 1;
                self.block(catch)?;
                self.line("end");
            }
            "php" => {
                self.line("try {");
                self.block(body)?;
                self.line("} catch (Exception $_ex) {");
                self.indent += 1;
                self.line(&format!("${} = $_ex->getMessage();", catch_var));
                self.indent -= 1;
                self.block(catch)?;
                self.line("}");
            }
            "go" => {
                self.line("func() {");
                self.indent += 1;
                self.line("defer func() {");
                self.indent += 1;
                self.line("if _r := recover(); _r != nil {");
                self.indent += 1;
                self.line(&format!("var {} any = _r", catch_var));
                self.block(catch)?;
                self.indent -= 1;
                self.line("}");
                self.indent -= 1;
                self.line("}()");
                self.block(body)?;
                self.indent -= 1;
                self.line("}()");
            }
            _ => {
                self.line("try {");
                self.block(body)?;
                self.line(&format!("}} catch ({}) {{", catch_var));
                self.block(catch)?;
                self.line("}");
            }
        }
        Ok(())
    }
}

impl Gen {
    // 💡 式を文字列へ変換する
    fn expr(&mut self, n: &Node) -> Result<String, String> {
        match n {
            Node::Await(val) => {
                let v = self.expr(val)?;
                match self.target.as_str() {
                    "python" | "javascript" | "typescript" => Ok(format!("(await {})", v)),
                    "go" => Ok(format!("(<-{})", v)),
                    "ruby" | "php" => Ok(format!("uni_await({})", v)),
                    _ => Err(format!(
                        "{}変換では非同期（async/await）は未対応です",
                        self.target
                    )),
                }
            }
            Node::Num(v) => Ok(format_float_g(*v)),
            Node::Str(v) => Ok(quote(v)),
            Node::Bool(v) => {
                if self.target == "python" {
                    Ok(if *v { "True" } else { "False" }.to_string())
                } else {
                    Ok(if *v { "true" } else { "false" }.to_string())
                }
            }
            Node::Null => match self.target.as_str() {
                "python" => Ok("None".to_string()),
                "ruby" => Ok("nil".to_string()),
                "php" | "go" => Ok("nil".to_string()),
                _ => Ok("null".to_string()),
            },
            Node::Ident(name) => Ok(self.ident(name)),
            Node::List(elems) => {
                let mut parts = Vec::new();
                for e in elems {
                    parts.push(self.expr(e)?);
                }
                if self.target == "go" {
                    return Ok(format!("[]any{{{}}}", parts.join(", ")));
                }
                if self.target == "php" {
                    return Ok(format!("[{}]", parts.join(", ")));
                }
                Ok(format!("[{}]", parts.join(", ")))
            }
            Node::Dict { keys, vals } => {
                let mut parts = Vec::new();
                for (i, k) in keys.iter().enumerate() {
                    let v = self.expr(&vals[i])?;
                    match self.target.as_str() {
                        "python" | "php" => {
                            parts.push(format!("{}: {}", quote(k), v));
                            if self.target == "php" {
                                let last = parts.len() - 1;
                                parts[last] = format!("{} => {}", quote(k), v);
                            }
                        }
                        "go" => {
                            parts.push(format!("{}: {}", quote(k), v));
                        }
                        "ruby" => {
                            parts.push(format!("{} => {}", quote(k), v));
                        }
                        _ => {
                            parts.push(format!("{}: {}", quote(k), v));
                        }
                    }
                }
                if self.target == "go" {
                    return Ok(format!("map[string]any{{{}}}", parts.join(", ")));
                }
                Ok(format!("{{{}}}", parts.join(", ")))
            }
            Node::Index { obj, idx } => {
                let o = self.expr(obj)?;
                let idx = self.expr(idx)?;
                if self.target == "go" {
                    return Ok(format!("uniIndex({}, {})", o, idx));
                }
                Ok(format!("{}[{}]", o, idx))
            }
            Node::Unary { op, v } => {
                let v = self.expr(v)?;
                if self.target == "go" {
                    if op == "-" {
                        return Ok(format!("uniNeg({})", v));
                    }
                    return Ok(format!("(!uniTruthy({}))", v));
                }
                if op == "!" && self.target == "python" {
                    return Ok(format!("(not {})", v));
                }
                Ok(format!("({}{})", op, v))
            }
            Node::Binary { op, l, r } => {
                let l = self.expr(l)?;
                let r = self.expr(r)?;
                let mut op = op.as_str();
                if self.target == "go" {
                    let helper = match op {
                        "+" => Some("uniAdd"),
                        "-" => Some("uniSub"),
                        "*" => Some("uniMul"),
                        "/" => Some("uniDiv"),
                        "%" => Some("uniMod"),
                        "==" => Some("uniEq"),
                        "!=" => Some("uniNe"),
                        "<" => Some("uniLt"),
                        "<=" => Some("uniLe"),
                        ">" => Some("uniGt"),
                        ">=" => Some("uniGe"),
                        _ => None,
                    };
                    if let Some(h) = helper {
                        return Ok(format!("{}({}, {})", h, l, r));
                    }
                    if op == "&&" {
                        return Ok(format!("(uniTruthy({}) && uniTruthy({}))", l, r));
                    }
                    if op == "||" {
                        return Ok(format!("(uniTruthy({}) || uniTruthy({}))", l, r));
                    }
                }
                if self.target == "python" {
                    if op == "&&" {
                        op = "and";
                    }
                    if op == "||" {
                        op = "or";
                    }
                }
                if self.target == "php" && op == "+" {
                    // 💡 文字列連結の判定は生成側では行わず注記する
                    return Ok(format!("({} + {})", l, r));
                }
                Ok(format!("({} {} {})", l, op, r))
            }
            Node::Member { obj, name } => {
                if self.target == "ruby" {
                    if let Node::Ident(id) = obj.as_ref() {
                        if id == "this" {
                            return Ok(format!("@{}", name));
                        }
                    }
                }
                let o = self.expr(obj)?;
                if self.target == "php" {
                    return Ok(format!("{}->{}", o, name));
                }
                Ok(format!("{}.{}", o, name))
            }
            Node::MethodCall { obj, name, args, .. } => {
                if let Node::Ident(id) = obj.as_ref() {
                    if id == "super" {
                        let mut parts = Vec::new();
                        for a in args {
                            parts.push(self.expr(a)?);
                        }
                        let joined = parts.join(", ");
                        return match self.target.as_str() {
                            "python" => {
                                let name = if name == "init" { "__init__" } else { name };
                                Ok(format!("super().{}({})", name, joined))
                            }
                            "javascript" | "typescript" => {
                                if name == "init" {
                                    Ok(format!("super({})", joined))
                                } else {
                                    Ok(format!("super.{}({})", name, joined))
                                }
                            }
                            "ruby" => {
                                if name == "init" {
                                    Ok(format!("super({})", joined))
                                } else {
                                    Ok(format!("super.{}({})", name, joined))
                                }
                            }
                            "php" => {
                                let name = if name == "init" {
                                    "__construct"
                                } else {
                                    name
                                };
                                Ok(format!("parent::{}({})", name, joined))
                            }
                            _ => Err(format!("{}変換では super は未対応です", self.target)),
                        };
                    }
                }
                let o = self.expr(obj)?;
                let mut parts = Vec::new();
                for a in args {
                    parts.push(self.expr(a)?);
                }
                if self.target == "php" {
                    return Ok(format!("{}->{}({})", o, name, parts.join(", ")));
                }
                Ok(format!("{}.{}({})", o, name, parts.join(", ")))
            }
            Node::Call { name, args, .. } => self.call_expr(name, args),
            _ => Err(format!("変換未対応の式です: {}", node_type_name(n))),
        }
    }
}

impl Gen {
    // 💡 関数呼び出し式を変換する（組み込み関数の振り分けを含む）
    fn call_expr(&mut self, name: &str, args: &[Node]) -> Result<String, String> {
        let mut parts = Vec::new();
        for a in args {
            parts.push(self.expr(a)?);
        }
        let joined = parts.join(", ");
        if name == "__callMethod" && self.target == "go" {
            return Ok(format!("uniCallMethod({})", joined));
        }
        match name {
            "print" => match self.target.as_str() {
                "python" => return Ok(format!("print({})", joined)),
                "javascript" | "typescript" => {
                    return Ok(format!("console.log({})", joined))
                }
                "ruby" => return Ok(format!("puts {}", joined)),
                "php" => return Ok(format!("echo {} . \"\\n\"", joined)),
                "go" => return Ok(format!("uniPrint({})", joined)),
                _ => {}
            },
            "len" => match self.target.as_str() {
                "python" | "php" => {
                    let func = if self.target == "php" { "count" } else { "len" };
                    return Ok(format!("{}({})", func, joined));
                }
                "javascript" | "typescript" => {
                    return Ok(format!("({}).length", parts[0]))
                }
                "ruby" => return Ok(format!("({}).length", parts[0])),
                "go" => return Ok(format!("uniLen({})", joined)),
                _ => {}
            },
            "range" => match self.target.as_str() {
                "python" => return Ok(format!("list(range({}))", joined)),
                "javascript" | "typescript" => {
                    return Ok(format!(
                        "Array.from({{length: {}}}, (_, i) => i)",
                        parts[0]
                    ))
                }
                "ruby" => return Ok(format!("(0...{}).to_a", parts[0])),
                "php" => return Ok(format!("range(0, {} - 1)", parts[0])),
                "go" => return Ok(format!("uniRange({})", joined)),
                _ => {}
            },
            "str" => match self.target.as_str() {
                "python" => return Ok(format!("str({})", joined)),
                "javascript" | "typescript" => {
                    return Ok(format!("String({})", joined))
                }
                "ruby" => return Ok(format!("({}).to_s", parts[0])),
                "php" => return Ok(format!("(string)({})", joined)),
                "go" => return Ok(format!("uniStr({})", joined)),
                _ => {}
            },
            "int" => match self.target.as_str() {
                "python" => return Ok(format!("int({})", joined)),
                "javascript" | "typescript" => {
                    return Ok(format!("Math.trunc(Number({}))", joined))
                }
                "ruby" => return Ok(format!("({}).to_i", parts[0])),
                "php" => return Ok(format!("(int)({})", joined)),
                "go" => return Ok(format!("uniInt({})", joined)),
                _ => {}
            },
            "push" => match self.target.as_str() {
                "python" => return Ok(format!("({} + [{}])", parts[0], parts[1])),
                "javascript" | "typescript" => {
                    return Ok(format!("([...({}), {}])", parts[0], parts[1]))
                }
                "ruby" => return Ok(format!("({} + [{}])", parts[0], parts[1])),
                "php" => {
                    return Ok(format!("array_merge({}, [{}])", parts[0], parts[1]))
                }
                "go" => {
                    return Ok(format!("append(uniList({}), {})", parts[0], parts[1]))
                }
                _ => {}
            },
            _ => {}
        }
        let first_is_upper = name
            .as_bytes()
            .first()
            .map(|b| b.is_ascii_uppercase())
            .unwrap_or(false);
        if self.target == "ruby" && first_is_upper {
            return Ok(format!("{}.new({})", name, joined));
        }
        if (self.target == "javascript" || self.target == "typescript") && first_is_upper {
            return Ok(format!("new {}({})", name, joined));
        }
        if self.target == "php" && first_is_upper {
            return Ok(format!("new {}({})", name, joined));
        }
        Ok(format!("{}({})", name, joined))
    }
}
