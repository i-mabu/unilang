// 📌 各言語へのコード生成
use crate::ast::{ClassDecl, FnDecl, Node, Program, StaticField};
use crate::checkhelpers::{GO_CHECK_HELPER, TS_CHECK_HELPER};
use crate::gencheck::add_runtime_checks;
use crate::genruntime::{build_typed_info, FnSig, TypedInfo};
use crate::lower::{
    bound_names, captured_top_vars, check_async_init, class_chain_of, class_fields,
    collect_classes, collect_refs, effective_classes, effective_methods_origin, ends_with_exit,
    ends_with_return, field_init_order_of, has_async, is_private_field_of, is_private_method_of,
    lower_classes, mark_captured_globals, native_flat_classes, private_member_name,
    resolve_static_field, resolve_static_method, FieldOrigin, MethodOrigin,
};
use crate::prelude::GO_PRELUDE;
use crate::reserved::rename_reserved_idents;
use crate::runtimecheck::type_contains_param;
use crate::typecheck::{normalize_type, type_base_args, type_param_set};
use std::collections::{HashMap, HashSet};
use std::rc::Rc;

struct Gen {
    target: String,
    sb: String,
    indent: usize,
    // 💡 classes / flat_classes はネイティブ生成の静的・private・平坦化解決用
    classes: HashMap<String, Rc<ClassDecl>>,
    flat_classes: HashSet<String>,
    // 💡 cur_defining は生成中メソッド・初期化子の定義クラス（private 解決用）
    cur_defining: Option<Rc<ClassDecl>>,
    cur_static: bool,
    // 💡 flat は生成中クラスが平坦化生成かどうか（super 直接解決用）
    flat: bool,
    // 💡 info は型情報・検査挿入の解析結果（静的型付けターゲットのみ）
    info: Option<TypedInfo>,
    // 💡 vars は型付け済み変数の型（Go/TypeScript 自然型付け用）
    vars: HashMap<String, String>,
    qual: String,
    type_params: Vec<String>,
    return_type: String,
    // 💡 top_vars は関数から参照されるトップレベル変数（PHP global 宣言用）
    top_vars: Vec<String>,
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
    let (transformed, _info) = crate::transform::transform_program(prog)?;
    let prog = &transformed;
    // 💡 非同期は全ターゲットでタスク型へ lowering する。
    // 💡 async な init だけは意味を統一できないため明示エラーにする。
    match target {
        "ruby" | "php" | "rust" | "java" | "csharp" | "kotlin" | "swift" | "c" | "cpp" => {
            check_async_init(prog, target)?;
        }
        _ => {}
    }
    // 💡 生成先の予約語と衝突する識別子は複製上で改名する（元ASTは保つ）
    let mut renamed = prog.clone();
    rename_reserved_idents(&mut renamed, target);
    mark_captured_globals(&mut renamed, target);
    let prog = &renamed;
    // 💡 静的型付けターゲットでは型情報解析と実行時検査挿入を行う
    let mut info: Option<TypedInfo> = None;
    let mut owned_prog: Option<Program> = None;
    if matches!(
        target,
        "go" | "typescript" | "rust" | "java" | "csharp" | "kotlin" | "swift" | "c" | "cpp"
    ) {
        let mut built = build_typed_info(prog);
        owned_prog = Some(add_runtime_checks(prog, &mut built).0);
        info = Some(built);
    }
    let prog: &Program = owned_prog.as_ref().unwrap_or(prog);
    let mut g = Gen {
        target: target.to_string(),
        sb: String::new(),
        indent: 0,
        classes: HashMap::new(),
        flat_classes: HashSet::new(),
        cur_defining: None,
        cur_static: false,
        flat: false,
        info,
        vars: HashMap::new(),
        qual: String::new(),
        type_params: Vec::new(),
        return_type: String::new(),
        top_vars: Vec::new(),
    };
    match target {
        "python" | "javascript" | "typescript" | "ruby" | "php" => {
            // 💡 静的/private/多重継承/宣言フィールドは平坦化生成で対応する
            for c in collect_classes(prog) {
                g.classes.insert(c.name.clone(), c);
            }
            g.flat_classes = native_flat_classes(prog);
            if target == "php" {
                g.top_vars = captured_top_vars(prog);
            }
            if target == "php" {
                g.line("<?php");
                g.sb.push_str(PHP_PRELUDE);
            }
            // 💡 print/str/len と文字列連結の整形はインタプリタの stringify に
            // 💡 合わせるため、各言語とも uni_str 系ヘルパーを同梱する
            match target {
                "python" => g.sb.push_str(PYTHON_PRELUDE),
                "javascript" => g.sb.push_str(JS_PRELUDE),
                "typescript" => {
                    g.sb.push_str(TS_PRELUDE);
                    g.sb.push_str(TS_CHECK_HELPER);
                }
                "ruby" => g.sb.push_str(RUBY_PRELUDE),
                _ => {}
            }
            if crate::transform::program_has_call(prog, "uniCheckType") {
                match target {
                    "python" => {
                        g.sb.push_str(crate::checkhelpers::PYTHON_CHECK_HELPER)
                    }
                    "javascript" => {
                        g.sb.push_str(crate::checkhelpers::JS_CHECK_HELPER)
                    }
                    "ruby" => g.sb.push_str(crate::checkhelpers::RUBY_CHECK_HELPER),
                    "php" => g.sb.push_str(crate::checkhelpers::PHP_CHECK_HELPER),
                    _ => {}
                }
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
            let classes = effective_classes(prog);
            let prog = lower_classes(prog);
            g.sb.push_str(GO_PRELUDE);
            g.sb.push_str(GO_CHECK_HELPER);
            if !classes.is_empty() {
                g.sb.push_str(&go_dispatch(&classes, g.info.as_ref()));
            }
            let mut fns: Vec<Rc<FnDecl>> = Vec::new();
            for s in &prog.stmts {
                if let Node::Fn(f) = s {
                    fns.push(f.clone());
                }
                // 💡 静的フィールドはパッケージ変数として宣言し、初期化は
                // main 内のクラス定義位置で行う（実行順を保つ）
                if let Node::Let {
                    name, global: true, ..
                } = s
                {
                    g.line(&format!("var {} any", name));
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
                if let Node::Let {
                    name,
                    val,
                    global: true,
                    ..
                } = s
                {
                    let v = g.expr(val)?;
                    g.line(&format!("{} = {}", name, v));
                    continue;
                }
                g.stmt(s)?;
            }
            g.indent -= 1;
            g.line("}");
        }
        "rust" | "java" | "csharp" => {
            return crate::typed::generate_typed(prog, target, g.info.as_ref());
        }
        "kotlin" | "swift" | "c" | "cpp" => {
            return crate::gen2::generate_gen2(prog, target, g.info.as_ref());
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

impl Gen {
    // 💡 semi は文末セミコロンが要るターゲットで ";" を返す
    fn semi(&self) -> &'static str {
        if matches!(self.target.as_str(), "javascript" | "typescript" | "php") {
            ";"
        } else {
            ""
        }
    }

    // 💡 class_ref は式がクラス名参照ならそのクラスを返す（同名変数での上書きは判別しない）
    fn class_ref(&self, n: &Node) -> Option<Rc<ClassDecl>> {
        if let Node::Ident(name) = n {
            return self.classes.get(name).cloned();
        }
        None
    }

    // 💡 static_access は静的フィールド参照の生成形（定義クラス側で共有）
    fn static_access(&self, defining: &Rc<ClassDecl>, f: &StaticField) -> String {
        let name = native_member_name(defining, &f.name, &f.visibility);
        match self.target.as_str() {
            "ruby" => format!("{}.instance_variable_get(:@{})", defining.name, name),
            "php" => format!("{}::${}", defining.name, name),
            _ => format!("{}.{}", defining.name, name),
        }
    }

    // 💡 static_call は静的メソッド呼び出しの生成形（定義クラス側で共有）
    fn static_call(&self, defining: &Rc<ClassDecl>, m: &FnDecl, args: &[String]) -> String {
        let name = native_member_name(defining, &m.name, &m.visibility);
        if self.target == "php" {
            format!("{}::{}({})", defining.name, name, args.join(", "))
        } else {
            format!("{}.{}({})", defining.name, name, args.join(", "))
        }
    }

    // 💡 obj_expr はメンバーアクセスのレシーバ式を生成する。
    // PHP では (new C())->m() のように new へ括弧が要る。
    fn obj_expr(&mut self, n: &Node) -> Result<String, String> {
        let o = self.expr(n)?;
        if self.target == "php" {
            if let Node::Call { name, .. } = n {
                if name
                    .as_bytes()
                    .first()
                    .map(|b| b.is_ascii_uppercase())
                    .unwrap_or(false)
                {
                    return Ok(format!("({})", o));
                }
            }
        }
        Ok(o)
    }

    // 💡 super_call は super.method() を第一親の定義への直接呼び出しにする。
    // 平坦化生成ではネイティブ継承が無いため、親クラスのメソッドを
    // 現在のインスタンスへ束縛して呼ぶ形で線形化の意味を保つ。
    fn super_call(&mut self, name: &str, args: &[String]) -> Result<String, String> {
        let defining = self.cur_defining.clone().unwrap();
        let parents = defining.parent_names();
        if parents.is_empty() {
            return Err(format!(
                "{}変換では親クラスが無い super は使えません",
                self.target
            ));
        }
        let parent_name = parents[0].clone();
        let joined = args.join(", ");
        if name == "init" {
            match self.target.as_str() {
                "python" => {
                    return Ok(format!(
                        "{}._uni_init(self{})",
                        parent_name,
                        arg_suffix(args)
                    ))
                }
                "javascript" | "typescript" => {
                    return Ok(format!(
                        "{}.prototype._uni_init.call(this{})",
                        parent_name,
                        arg_suffix(args)
                    ))
                }
                "ruby" | "php" => {
                    if !self.flat {
                        // 💡 単純生成の子では親 initialize（フィールド初期化込み）を呼ぶ
                        if self.target == "ruby" {
                            return Ok(format!(
                                "{}.instance_method(:initialize).bind_call(self{})",
                                parent_name,
                                arg_suffix(args)
                            ));
                        }
                        return Ok(format!(
                            "(new ReflectionMethod(\"{}\", \"__construct\"))->invoke($this{})",
                            parent_name,
                            arg_suffix(args)
                        ));
                    }
                    // 💡 平坦化では定義クラス修飾コピー（_uni_m_定義_init）を呼ぶ。
                    // Ruby の bind_call / PHP の Reflection invoke はレシーバが
                    // 宣言クラスのインスタンスでないと失敗するため使わない。
                    let mut defining_name = parent_name.clone();
                    if let Some(parent_cls) = self.classes.get(&parent_name).cloned() {
                        if let Some((def, _)) =
                            resolve_static_method(&parent_cls, "init", &self.classes)
                        {
                            defining_name = def.name.clone();
                        }
                    }
                    let copy_name = format!("_uni_m_{}_init", defining_name);
                    if self.target == "ruby" {
                        return Ok(format!("self.send(:{}{})", copy_name, arg_suffix(args)));
                    }
                    return Ok(format!("$this->{}({})", copy_name, joined));
                }
                _ => {}
            }
        }
        // 💡 静的メソッドの super は定義クラスの静的呼び出しにする
        if let Some(parent_cls) = self.classes.get(&parent_name).cloned() {
            if let Some((def, m)) = resolve_static_method(&parent_cls, name, &self.classes) {
                if m.static_ {
                    return Ok(self.static_call(&def, &m, args));
                }
                let native = native_member_name(&def, name, &m.visibility);
                match self.target.as_str() {
                    "python" => {
                        return Ok(format!(
                            "{}.{}(self{})",
                            parent_name,
                            native,
                            arg_suffix(args)
                        ))
                    }
                    "javascript" | "typescript" => {
                        return Ok(format!(
                            "{}.prototype.{}.call(this{})",
                            parent_name,
                            native,
                            arg_suffix(args)
                        ))
                    }
                    "ruby" => {
                        if self.flat {
                            return Ok(format!(
                                "self.send(:_uni_m_{}_{}{})",
                                def.name,
                                name,
                                arg_suffix(args)
                            ));
                        }
                        return Ok(format!(
                            "{}.instance_method(:{}).bind_call(self{})",
                            parent_name,
                            native,
                            arg_suffix(args)
                        ));
                    }
                    "php" => {
                        if self.flat {
                            return Ok(format!("$this->_uni_m_{}_{}({})", def.name, name, joined));
                        }
                        return Ok(format!(
                            "(new ReflectionMethod(\"{}\", \"{}\"))->invoke($this{})",
                            parent_name,
                            native,
                            arg_suffix(args)
                        ));
                    }
                    _ => {}
                }
            }
        }
        Err(format!(
            "{}変換では super.{} の解決先がありません",
            self.target, name
        ))
    }
}

// 💡 native_member_name は生成側メンバー名（private は定義クラス修飾）
fn native_member_name(defining: &ClassDecl, name: &str, visibility: &str) -> String {
    if visibility == "private" {
        private_member_name(defining, name)
    } else {
        name.to_string()
    }
}

// 💡 arg_suffix は ", a, b" 形式の引数接尾辞を返す（無ければ ""）
fn arg_suffix(args: &[String]) -> String {
    if args.is_empty() {
        String::new()
    } else {
        format!(", {}", args.join(", "))
    }
}

// 💡 goDispatch は lowering したクラスのメソッドディスパッチを生成する
fn go_dispatch(classes: &[Rc<ClassDecl>], info: Option<&TypedInfo>) -> String {
    let mut sb = String::new();
    sb.push_str("func uniCallMethod(obj any, name string, args ...any) any {\n");
    sb.push_str("    m, _ := obj.(map[string]any)\n");
    sb.push_str("    switch fmt.Sprintf(\"%v.%s\", m[\"__class\"], name) {\n");
    for c in classes {
        for m in &c.methods {
            if m.name == "init" {
                continue;
            }
            let sig = info
                .map(|info| info.method_signature(c, m, "go"))
                .unwrap_or_default();
            let mut call_args = vec![cast_go_expr("obj", &sig_param(&sig, 0), &sig.type_params)];
            for i in 0..m.params.len() {
                let typed = sig_param(&sig, i + 1);
                let mut arg = format!("args[{}]", i);
                if !typed.is_empty()
                    && !type_contains_param(&typed, &type_param_set(&sig.type_params))
                {
                    arg = cast_go_expr(&arg, &typed, &sig.type_params);
                }
                call_args.push(arg);
            }
            let instantiation = if sig.type_params.is_empty() {
                String::new()
            } else {
                format!("[{}]", vec!["any"; sig.type_params.len()].join(", "))
            };
            sb.push_str(&format!(
                "    case {}:\n        return {}{}({})\n",
                quote(&format!("{}.{}", c.name, m.name)),
                format!("{}_{}", c.name, m.name),
                instantiation,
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
        Node::Lambda { .. } => "*main.Lambda",
        Node::CallExpr { .. } => "*main.CallExpr",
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
pub(crate) fn format_float_g(v: f64) -> String {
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
        if stmts.is_empty() && self.target == "python" {
            self.line("pass");
        }
        for s in stmts {
            self.stmt(s)?;
        }
        self.indent -= 1;
        Ok(())
    }

    // 💡 文を1つ出力する（トップレベル関数・入れ子関数はクラス文脈を引き継がない）
    fn stmt(&mut self, s: &Node) -> Result<(), String> {
        if let Node::Fn(f) = s {
            let saved = (self.cur_defining.clone(), self.cur_static, self.flat);
            self.cur_defining = None;
            self.cur_static = false;
            self.flat = false;
            if !f.defining_class.is_empty() {
                if let Some(c) = self.classes.get(&f.defining_class).cloned() {
                    self.cur_defining = Some(c);
                    self.flat = self.flat_classes.contains(&f.defining_class);
                }
            }
            let result = self.stmt_inner(s);
            self.cur_defining = saved.0;
            self.cur_static = saved.1;
            self.flat = saved.2;
            return result;
        }
        self.stmt_inner(s)
    }

    // 💡 stmt_inner は文の実体を出力する
    fn stmt_inner(&mut self, s: &Node) -> Result<(), String> {
        match s {
            Node::Let {
                name,
                val,
                type_: type_annot,
                global,
                ..
            } => {
                let v = self.expr(val)?;
                let typed = self.typed_let_type(name, type_annot, *global);
                if !typed.is_empty() {
                    self.vars.insert(name.clone(), typed.clone());
                } else {
                    self.vars.remove(name);
                }
                match self.target.as_str() {
                    "javascript" => self.line(&format!("let {} = {};", name, v)),
                    "typescript" => {
                        let ts = if typed.is_empty() {
                            "any".to_string()
                        } else {
                            ts_type_name(&typed)
                        };
                        self.line(&format!("let {}: {} = {};", name, ts, v))
                    }
                    "go" => {
                        if !typed.is_empty() {
                            let converted = self.convert_go(val, &v, &typed);
                            let gt = go_type_name(&typed, &self.type_params);
                            self.line(&format!("var {} {} = {}", name, gt, converted));
                        } else {
                            self.line(&format!("var {} any = {}", name, v));
                        }
                        self.line(&format!("_ = {}", name));
                    }
                    "php" => self.line(&format!("${} = {};", name, v)),
                    _ => self.line(&format!("{} = {}", name, v)),
                }
            }
            Node::Assign { target, val } => {
                let mut v = self.expr(val)?;
                if self.target == "go" {
                    if let Node::Ident(id) = target.as_ref() {
                        if let Some(typed) = self.vars.get(id).cloned() {
                            if !typed.is_empty() {
                                v = self.convert_go(val, &v, &typed);
                            }
                        }
                    }
                }
                // 💡 静的フィールド・private フィールドへの代入は定義クラス側へつなぐ
                if self.target != "go" {
                    if let Node::Member { obj, name } = target.as_ref() {
                        if let Some(cls) = self.class_ref(obj) {
                            if let Some((defining, f)) =
                                resolve_static_field(&cls, name, &self.classes)
                            {
                                let member = native_member_name(&defining, &f.name, &f.visibility);
                                if self.target == "ruby" {
                                    self.line(&format!(
                                        "{}.instance_variable_set(:@{}, {})",
                                        defining.name, member, v
                                    ));
                                } else {
                                    let access = self.static_access(&defining, &f);
                                    let semi = self.semi();
                                    self.line(&format!("{} = {}{}", access, v, semi));
                                }
                                return Ok(());
                            }
                        }
                        let cur = self.cur_defining.clone();
                        if is_private_field_of(cur.as_ref(), name) {
                            let defining = cur.unwrap();
                            let member = private_member_name(&defining, name);
                            if self.target == "ruby" {
                                if let Node::Ident(id) = obj.as_ref() {
                                    if id == "this" {
                                        self.line(&format!("@{} = {}", member, v));
                                        return Ok(());
                                    }
                                }
                                let o = self.obj_expr(obj)?;
                                self.line(&format!(
                                    "{}.instance_variable_set(:@{}, {})",
                                    o, member, v
                                ));
                                return Ok(());
                            }
                            let o = self.obj_expr(obj)?;
                            let sep = if self.target == "php" { "->" } else { "." };
                            let semi = self.semi();
                            self.line(&format!("{}{}{} = {}{}", o, sep, member, v, semi));
                            return Ok(());
                        }
                    }
                }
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
                if self.target == "php" {
                    if let Node::Index { obj, idx } = target.as_ref() {
                        if let Node::Index {
                            obj: _,
                            idx: inner_idx,
                        } = obj.as_ref()
                        {
                            if let Node::Str(key) = inner_idx.as_ref() {
                                if key == crate::transform::BOX_KEY {
                                    let box_expr = self.expr(obj)?;
                                    let iv = self.expr(idx)?;
                                    self.line(&format!("$__uniBoxTmp = {};", box_expr));
                                    self.line(&format!("$__uniBoxTmp[{}] = {};", iv, v));
                                    self.line(&format!("{} = $__uniBoxTmp;", box_expr));
                                    return Ok(());
                                }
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
                let iter_expr = self.expr(iter)?;
                match self.target.as_str() {
                    "python" => {
                        self.line(&format!("for {} in {}:", var, iter_expr));
                        return self.block(body);
                    }
                    "ruby" => {
                        self.line(&format!("for {} in {}", var, iter_expr));
                        self.block(body)?;
                        self.line("end");
                    }
                    "php" => {
                        self.line(&format!("foreach ({} as ${}) {{", iter_expr, var));
                        self.block(body)?;
                        self.line("}");
                    }
                    "go" => {
                        let elem_typed = match &self.info {
                            Some(info) => {
                                info.local_type_for(&self.qual, var, "go", &self.type_params)
                            }
                            None => String::new(),
                        };
                        let old_var = self.vars.get(var).cloned();
                        if !elem_typed.is_empty() {
                            self.line(&format!("for _, _item := range uniList({}) {{", iter_expr));
                            self.indent += 1;
                            let converted = cast_go_expr("_item", &elem_typed, &self.type_params);
                            let gt = go_type_name(&elem_typed, &self.type_params);
                            self.line(&format!("var {} {} = {}", var, gt, converted));
                            self.indent -= 1;
                            self.vars.insert(var.clone(), elem_typed.clone());
                            self.block(body)?;
                            self.line("}");
                        } else {
                            self.vars.remove(var);
                            self.line(&format!(
                                "for _, {} := range uniList({}) {{",
                                var, iter_expr
                            ));
                            self.block(body)?;
                            self.line("}");
                        }
                        match old_var {
                            Some(old) => {
                                self.vars.insert(var.clone(), old);
                            }
                            None => {
                                self.vars.remove(var);
                            }
                        }
                    }
                    "typescript" => {
                        let old_var = self.vars.get(var).cloned();
                        let elem_typed = match &self.info {
                            Some(info) => info.local_type_for(
                                &self.qual,
                                var,
                                "typescript",
                                &self.type_params,
                            ),
                            None => String::new(),
                        };
                        if !elem_typed.is_empty() {
                            self.vars.insert(var.clone(), elem_typed);
                        } else {
                            self.vars.remove(var);
                        }
                        self.line(&format!("for (let {} of {}) {{", var, iter_expr));
                        self.block(body)?;
                        self.line("}");
                        match old_var {
                            Some(old) => {
                                self.vars.insert(var.clone(), old);
                            }
                            None => {
                                self.vars.remove(var);
                            }
                        }
                    }
                    _ => {
                        let kw = "let";
                        self.line(&format!("for ({} {} of {}) {{", kw, var, iter_expr));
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
                let mut v = match val {
                    Some(val) => self.expr(val)?,
                    None => self.expr(&Node::Null)?,
                };
                if self.target == "go" && !self.return_type.is_empty() {
                    let node = val.as_deref().cloned().unwrap_or(Node::Null);
                    let rt = self.return_type.clone();
                    v = self.convert_go(&node, &v, &rt);
                }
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

    // 💡 関数定義を出力する
    fn fn_stmt(&mut self, n: &FnDecl) -> Result<(), String> {
        match self.target.as_str() {
            "python" => {
                let prefix = if n.async_ { "async def " } else { "def " };
                self.line(&format!("{}{}({}):", prefix, n.name, n.params.join(", ")));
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
                self.line(&format!("function {}({}) {{", n.name, params.join(", ")));
                if n.async_ {
                    self.php_async_body(&n.params, &n.body)?;
                } else {
                    self.emit_php_globals(&n.params, &n.body);
                    self.block(&n.body)?;
                }
                self.line("}");
            }
            "go" => {
                let sig = match &self.info {
                    Some(info) => info.signature_for(n, "go"),
                    None => FnSig::default(),
                };
                let params: Vec<String> = n
                    .params
                    .iter()
                    .enumerate()
                    .map(|(i, p)| {
                        let typed = sig_param(&sig, i);
                        if typed.is_empty() {
                            format!("{} any", p)
                        } else {
                            format!("{} {}", p, go_type_name(&typed, &sig.type_params))
                        }
                    })
                    .collect();
                let tp = if sig.type_params.is_empty() {
                    String::new()
                } else {
                    let parts: Vec<String> = sig
                        .type_params
                        .iter()
                        .map(|t| format!("{} any", t))
                        .collect();
                    format!("[{}]", parts.join(", "))
                };
                let ret_type = if sig.return_type.is_empty() {
                    "any".to_string()
                } else {
                    go_type_name(&sig.return_type, &sig.type_params)
                };
                let saved = (
                    self.vars.clone(),
                    self.qual.clone(),
                    self.type_params.clone(),
                    self.return_type.clone(),
                );
                self.vars = saved.0.clone();
                for (i, p) in n.params.iter().enumerate() {
                    let typed = sig_param(&sig, i);
                    if !typed.is_empty() {
                        self.vars.insert(p.clone(), typed);
                    } else {
                        self.vars.remove(p);
                    }
                }
                self.qual = sig.qual.clone();
                self.type_params = sig.type_params.clone();
                self.return_type = if n.async_ {
                    String::new()
                } else {
                    sig.return_type.clone()
                };
                let result = (|| -> Result<(), String> {
                    if n.async_ {
                        // 💡 async は chan any を返す goroutine へ lowering する
                        self.line(&format!(
                            "func {}{}({}) chan any {{",
                            n.name,
                            tp,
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
                        "func {}{}({}) {} {{",
                        n.name,
                        tp,
                        params.join(", "),
                        ret_type
                    ));
                    self.block(&n.body)?;
                    if !ends_with_return(&n.body) {
                        self.line("    return nil");
                    }
                    self.line("}");
                    Ok(())
                })();
                self.vars = saved.0;
                self.qual = saved.1;
                self.type_params = saved.2;
                self.return_type = saved.3;
                result?;
            }
            "typescript" => {
                let sig = match &self.info {
                    Some(info) => info.signature_for(n, "typescript"),
                    None => FnSig::default(),
                };
                let params: Vec<String> = n
                    .params
                    .iter()
                    .enumerate()
                    .map(|(i, p)| {
                        let typed = sig_param(&sig, i);
                        if typed.is_empty() {
                            format!("{}: any", p)
                        } else {
                            format!("{}: {}", p, ts_type_name(&typed))
                        }
                    })
                    .collect();
                let tp = if sig.type_params.is_empty() {
                    String::new()
                } else {
                    format!("<{}>", sig.type_params.join(", "))
                };
                let prefix = if n.async_ {
                    "async function "
                } else {
                    "function "
                };
                let ret = if sig.return_type.is_empty() {
                    "any".to_string()
                } else {
                    ts_type_name(&sig.return_type)
                };
                let ret = if n.async_ {
                    format!("Promise<{}>", ret)
                } else {
                    ret
                };
                let saved = (
                    self.vars.clone(),
                    self.qual.clone(),
                    self.type_params.clone(),
                    self.return_type.clone(),
                );
                self.vars = saved.0.clone();
                for (i, p) in n.params.iter().enumerate() {
                    let typed = sig_param(&sig, i);
                    if !typed.is_empty() {
                        self.vars.insert(p.clone(), typed);
                    } else {
                        self.vars.remove(p);
                    }
                }
                self.qual = sig.qual.clone();
                self.type_params = sig.type_params.clone();
                self.return_type = sig.return_type.clone();
                self.line(&format!(
                    "{}{}{}({}): {} {{",
                    prefix,
                    n.name,
                    tp,
                    params.join(", "),
                    ret
                ));
                let result = self.block(&n.body);
                self.vars = saved.0;
                self.qual = saved.1;
                self.type_params = saved.2;
                self.return_type = saved.3;
                result?;
                self.line("}");
            }
            _ => {
                let prefix = if n.async_ {
                    "async function "
                } else {
                    "function "
                };
                self.line(&format!("{}{}({}) {{", prefix, n.name, n.params.join(", ")));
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

    // 💡 php_global_names は関数本体で参照されるトップレベル変数のうち、
    // 引数・ローカルで束縛されていないものを定義順に返す
    fn php_global_names(&self, params: &[String], body: &[Node]) -> Vec<String> {
        if self.top_vars.is_empty() {
            return Vec::new();
        }
        let bound = bound_names(params, body);
        let mut refs = HashSet::new();
        for s in body {
            collect_refs(s, &mut refs);
        }
        self.top_vars
            .iter()
            .filter(|name| refs.contains(*name) && !bound.contains(*name))
            .cloned()
            .collect()
    }

    // 💡 emit_php_globals は関数・メソッド本体の先頭に global 宣言を出す
    fn emit_php_globals(&mut self, params: &[String], body: &[Node]) {
        let names = self.php_global_names(params, body);
        if names.is_empty() {
            return;
        }
        let parts: Vec<String> = names.iter().map(|n| format!("${}", n)).collect();
        self.indent += 1;
        self.line(&format!("global {};", parts.join(", ")));
        self.indent -= 1;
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
        self.line(&format!("return new UniTask(function(){} {{", use_clause));
        self.indent += 1;
        let names = self.php_global_names(params, body);
        if !names.is_empty() {
            let parts: Vec<String> = names.iter().map(|n| format!("${}", n)).collect();
            self.line(&format!("global {};", parts.join(", ")));
        }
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

// 📌 Python 生成コード用ヘルパー（print/str/len・文字列連結の整形統一）
const PYTHON_PRELUDE: &str = r#"def uni_str(v):
    if v is None:
        return "null"
    if isinstance(v, bool):
        return "true" if v else "false"
    if isinstance(v, float):
        if v != v:
            return "NaN"
        if v == float("inf"):
            return "+Inf"
        if v == float("-inf"):
            return "-Inf"
        return str(int(v)) if v.is_integer() else repr(v)
    if isinstance(v, str):
        return v
    if isinstance(v, (list, tuple)):
        return "[" + ", ".join(uni_str(x) for x in v) + "]"
    if isinstance(v, dict):
        if "__uni_lambda" in v and "__uni_env" in v:
            return "<lambda>"
        return "{" + ", ".join(str(k) + ": " + uni_str(x) for k, x in v.items() if not str(k).startswith("_uni_priv_")) + "}"
    if type(v).__name__ == "coroutine":
        return "<task>"
    if hasattr(v, "__dict__"):
        return "{" + ", ".join(k + ": " + uni_str(x) for k, x in vars(v).items() if not k.startswith("_uni_priv_")) + "}"
    return str(v)
def uni_print(*args):
    print(" ".join(uni_str(a) for a in args))
def uni_len(v):
    if isinstance(v, (str, list, tuple, dict)):
        return len(v)
    if hasattr(v, "__dict__") and type(v).__name__ != "coroutine":
        return len([k for k in vars(v) if not k.startswith("_uni_priv_")])
    raise TypeError("len: 対象外の型です")
def uni_add(a, b):
    if isinstance(a, str) or isinstance(b, str):
        return uni_str(a) + uni_str(b)
    return a + b

"#;

// 📌 JavaScript 生成コード用ヘルパー（print/str/len・文字列連結の整形統一）
const JS_PRELUDE: &str = r#"function uniStr(v) {
    if (v === null || v === undefined) return "null";
    if (typeof v === "boolean") return v ? "true" : "false";
    if (typeof v === "number") {
        if (v === Infinity) return "+Inf";
        if (v === -Infinity) return "-Inf";
        return String(v);
    }
    if (typeof v === "string") return v;
    if (Array.isArray(v)) return "[" + v.map(uniStr).join(", ") + "]";
    if (typeof v === "object") {
        if (typeof Promise !== "undefined" && v instanceof Promise) return "<task>";
        if ("__uni_lambda" in v && "__uni_env" in v) return "<lambda>";
        if (v instanceof Error) return v.message;
        const parts = [];
        for (const k of Object.keys(v)) {
            if (k.startsWith("_uni_priv_") || k === "__class" || k === "__typeArgs") continue;
            parts.push(k + ": " + uniStr(v[k]));
        }
        return "{" + parts.join(", ") + "}";
    }
    return String(v);
}
function uniPrint(...args) {
    console.log(args.map(uniStr).join(" "));
    return null;
}
function uniLen(v) {
    if (typeof v === "string") return [...v].length;
    if (Array.isArray(v)) return v.length;
    if (typeof v === "object" && v !== null && !(typeof Promise !== "undefined" && v instanceof Promise)) {
        return Object.keys(v).filter((k) => !k.startsWith("_uni_priv_") && k !== "__class" && k !== "__typeArgs").length;
    }
    throw new TypeError("len: 対象外の型です");
}
function uniAdd(a, b) {
    if (typeof a === "string" || typeof b === "string") return uniStr(a) + uniStr(b);
    return a + b;
}

"#;

// 📌 TypeScript 生成コード用ヘルパー（print/str/len・文字列連結の整形統一）
const TS_PRELUDE: &str = r#"function uniStr(v: any): string {
    if (v === null || v === undefined) return "null";
    if (typeof v === "boolean") return v ? "true" : "false";
    if (typeof v === "number") {
        if (v === Infinity) return "+Inf";
        if (v === -Infinity) return "-Inf";
        return String(v);
    }
    if (typeof v === "string") return v;
    if (Array.isArray(v)) return "[" + v.map(uniStr).join(", ") + "]";
    if (typeof v === "object") {
        if (typeof Promise !== "undefined" && v instanceof Promise) return "<task>";
        if ("__uni_lambda" in v && "__uni_env" in v) return "<lambda>";
        if (v instanceof Error) return v.message;
        const parts: string[] = [];
        for (const k of Object.keys(v)) {
            if (k.startsWith("_uni_priv_") || k === "__class" || k === "__typeArgs") continue;
            parts.push(k + ": " + uniStr(v[k]));
        }
        return "{" + parts.join(", ") + "}";
    }
    return String(v);
}
function uniPrint(...args: any[]): any {
    console.log(args.map(uniStr).join(" "));
    return null;
}
function uniLen(v: any): number {
    if (typeof v === "string") return [...v].length;
    if (Array.isArray(v)) return v.length;
    if (typeof v === "object" && v !== null && !(typeof Promise !== "undefined" && v instanceof Promise)) {
        return Object.keys(v).filter((k) => !k.startsWith("_uni_priv_") && k !== "__class" && k !== "__typeArgs").length;
    }
    throw new TypeError("len: 対象外の型です");
}
function uniAdd(a: any, b: any): any {
    if (typeof a === "string" || typeof b === "string") return uniStr(a) + uniStr(b);
    return a + b;
}

"#;

// 📌 Ruby 生成コード用ヘルパー（print/str/len・文字列連結の整形統一）
const RUBY_PRELUDE: &str = r#"def uni_str(v)
    return "null" if v.nil?
    return v ? "true" : "false" if v.is_a?(TrueClass) || v.is_a?(FalseClass)
    if v.is_a?(Float)
        return "NaN" if v.nan?
        return "+Inf" if v == Float::INFINITY
        return "-Inf" if v == -Float::INFINITY
        return v.to_i.to_s if v == v.truncate
        return v.to_s
    end
    return v if v.is_a?(String)
    return "[" + v.map { |x| uni_str(x) }.join(", ") + "]" if v.is_a?(Array)
    if v.is_a?(Hash)
        return "<lambda>" if v.key?("__uni_lambda") && v.key?("__uni_env")
        parts = []
        v.each { |k, x| parts << (k.to_s + ": " + uni_str(x)) unless k.to_s.start_with?("_uni_priv_") }
        return "{" + parts.join(", ") + "}"
    end
    return "<task>" if defined?(UniTask) && v.is_a?(UniTask)
    return v.to_s if v.is_a?(Numeric)
    parts = []
    v.instance_variables.each do |name|
        key = name.to_s[1..-1]
        parts << (key + ": " + uni_str(v.instance_variable_get(name))) unless key.start_with?("_uni_priv_")
    end
    "{" + parts.join(", ") + "}"
end
def uni_print(*args)
    puts args.map { |a| uni_str(a) }.join(" ")
    nil
end
def uni_len(v)
    return v.length if v.is_a?(String) || v.is_a?(Array) || v.is_a?(Hash)
    if !v.nil? && !v.is_a?(TrueClass) && !v.is_a?(FalseClass) && !v.is_a?(Numeric) && !(defined?(UniTask) && v.is_a?(UniTask))
        return v.instance_variables.count { |name| !name.to_s[1..-1].start_with?("_uni_priv_") }
    end
    raise TypeError, "len: 対象外の型です"
end
def uni_add(a, b)
    return uni_str(a) + uni_str(b) if a.is_a?(String) || b.is_a?(String)
    a + b
end

"#;

// 📌 PHP 生成コード用ヘルパー（print/str/len・文字列連結の整形統一）
const PHP_PRELUDE: &str = r#"function uni_str($v) {
    if ($v === null) { return "null"; }
    if (is_bool($v)) { return $v ? "true" : "false"; }
    if ($v instanceof ArrayObject) { $v = $v->getArrayCopy(); }
    if (is_array($v) && isset($v["__uni_lambda"]) && isset($v["__uni_env"])) { return "<lambda>"; }
    if (is_float($v)) {
        if (is_nan($v)) { return "NaN"; }
        if (is_infinite($v)) { return $v > 0 ? "+Inf" : "-Inf"; }
        if (floor($v) === $v && abs($v) < 1e15) { return (string)(int)$v; }
        return (string)$v;
    }
    if (is_array($v)) {
        $parts = [];
        foreach ($v as $k => $x) { $parts[] = is_int($k) ? uni_str($x) : $k . ": " . uni_str($x); }
        $isList = $v === [] || array_keys($v) === range(0, count($v) - 1);
        return $isList ? "[" . implode(", ", $parts) . "]" : "{" . implode(", ", $parts) . "}";
    }
    if (is_object($v)) {
        if (method_exists($v, "__toString")) { return (string)$v; }
        $parts = [];
        foreach (get_object_vars($v) as $k => $x) {
            if (str_starts_with($k, "_uni_priv_")) { continue; }
            $parts[] = $k . ": " . uni_str($x);
        }
        return "{" . implode(", ", $parts) . "}";
    }
    return (string)$v;
}
function uni_print(...$args) {
    echo implode(" ", array_map("uni_str", $args)) . "\n";
    return null;
}
function uni_len($v) {
    if ($v instanceof ArrayObject) { $v = $v->getArrayCopy(); }
    if (is_string($v)) {
        $n = preg_match_all("/./us", $v);
        return $n === false ? strlen($v) : $n;
    }
    if (is_array($v)) { return count($v); }
    if (is_object($v) && !($v instanceof UniTask)) {
        $n = 0;
        foreach (get_object_vars($v) as $k => $x) {
            if (!str_starts_with($k, "_uni_priv_")) { $n++; }
        }
        return $n;
    }
    throw new TypeError("len: 対象外の型です");
}
function uni_add($a, $b) {
    if (is_string($a) || is_string($b)) { return uni_str($a) . uni_str($b); }
    return $a + $b;
}

"#;

impl Gen {
    // 💡 クラス定義を出力する（平坦化が要るクラスは flat_class_stmt へ）
    fn class_stmt(&mut self, n: &Rc<ClassDecl>) -> Result<(), String> {
        if self.flat_classes.contains(&n.name) {
            return self.flat_class_stmt(n);
        }
        let saved = (self.cur_defining.clone(), self.cur_static, self.flat);
        self.cur_defining = Some(n.clone());
        self.cur_static = false;
        self.flat = false;
        let result = self.class_stmt_simple(n);
        self.cur_defining = saved.0;
        self.cur_static = saved.1;
        self.flat = saved.2;
        result
    }

    // 💡 class_stmt_simple は単純なクラスをネイティブ継承で出力する
    fn class_stmt_simple(&mut self, n: &Rc<ClassDecl>) -> Result<(), String> {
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
                } else if self.target == "typescript"
                    && !n.parent_type_args.is_empty()
                    && !n.parent_type_args[0].is_empty()
                {
                    format!(
                        " extends {}<{}>",
                        n.parent,
                        n.parent_type_args[0].join(", ")
                    )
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
                if self.target == "typescript" {
                    for field in &fields {
                        let mut field_type = "any".to_string();
                        if let Some(info) = &self.info {
                            if let Some(t) = info.fields.get(&format!("{}.{}", n.name, field)) {
                                if info.target_eligible("typescript", t, &n.type_params, true) {
                                    field_type = t.clone();
                                }
                            }
                        }
                        self.line(&format!("{}!: {};", field, ts_type_name(&field_type)));
                    }
                }
                for m in &n.methods {
                    let name = if m.name == "init" {
                        "constructor"
                    } else {
                        &m.name
                    };
                    if self.target != "typescript" {
                        let prefix = if m.async_ && name != "constructor" {
                            "async "
                        } else {
                            ""
                        };
                        self.line(&format!("{}{}({}) {{", prefix, name, m.params.join(", ")));
                        self.block(&m.body)?;
                        self.line("}");
                        continue;
                    }
                    let sig = match &self.info {
                        Some(info) => info.signature_for_qual(
                            m,
                            &format!("{}.{}", n.name, m.name),
                            "typescript",
                        ),
                        None => FnSig::default(),
                    };
                    let params: Vec<String> = m
                        .params
                        .iter()
                        .enumerate()
                        .map(|(i, p)| {
                            let typed = sig_param(&sig, i);
                            if typed.is_empty() {
                                format!("{}: any", p)
                            } else {
                                format!("{}: {}", p, ts_type_name(&typed))
                            }
                        })
                        .collect();
                    let mut extra_tp: Vec<String> = Vec::new();
                    for t in &sig.type_params {
                        if !n.type_params.contains(t) {
                            extra_tp.push(t.clone());
                        }
                    }
                    let method_tp = if extra_tp.is_empty() || name == "constructor" {
                        String::new()
                    } else {
                        format!("<{}>", extra_tp.join(", "))
                    };
                    let prefix = if m.async_ && name != "constructor" {
                        "async "
                    } else {
                        ""
                    };
                    let ret_suffix = if name == "constructor" {
                        String::new()
                    } else {
                        let ret = if sig.return_type.is_empty() {
                            "any".to_string()
                        } else {
                            ts_type_name(&sig.return_type)
                        };
                        if m.async_ {
                            format!(": Promise<{}>", ret)
                        } else {
                            format!(": {}", ret)
                        }
                    };
                    let saved = (
                        self.vars.clone(),
                        self.qual.clone(),
                        self.type_params.clone(),
                        self.return_type.clone(),
                    );
                    self.vars = saved.0.clone();
                    for (i, p) in m.params.iter().enumerate() {
                        let typed = sig_param(&sig, i);
                        if !typed.is_empty() {
                            self.vars.insert(p.clone(), typed);
                        } else {
                            self.vars.remove(p);
                        }
                    }
                    let this_type = if n.type_params.is_empty() {
                        n.name.clone()
                    } else {
                        format!("{}<{}>", n.name, n.type_params.join(", "))
                    };
                    self.vars.insert("this".to_string(), this_type);
                    self.qual = format!("{}.{}", n.name, m.name);
                    self.type_params = sig.type_params.clone();
                    self.return_type = sig.return_type.clone();
                    self.line(&format!(
                        "{}{}{}({}){} {{",
                        prefix,
                        name,
                        method_tp,
                        params.join(", "),
                        ret_suffix
                    ));
                    let result = self.block(&m.body);
                    self.vars = saved.0;
                    self.qual = saved.1;
                    self.type_params = saved.2;
                    self.return_type = saved.3;
                    result?;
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
                    let attrs: Vec<String> = fields.iter().map(|f| format!(":{}", f)).collect();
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
                    let params: Vec<String> = m.params.iter().map(|p| format!("${}", p)).collect();
                    self.line(&format!(
                        "public function {}({}) {{",
                        name,
                        params.join(", ")
                    ));
                    if m.async_ {
                        self.php_async_body(&m.params, &m.body)?;
                    } else {
                        self.emit_php_globals(&m.params, &m.body);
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

    // 💡 ctx_block は定義クラス文脈でメソッド本体を生成する
    fn ctx_block(
        &mut self,
        defining: &Rc<ClassDecl>,
        static_: bool,
        body: &[Node],
    ) -> Result<(), String> {
        let saved = (self.cur_defining.clone(), self.cur_static, self.flat);
        self.cur_defining = Some(defining.clone());
        self.cur_static = static_;
        self.flat = true;
        let result = self.block(body);
        self.cur_defining = saved.0;
        self.cur_static = saved.1;
        self.flat = saved.2;
        result
    }

    // 💡 ctx_expr は定義クラス文脈で初期化子式を生成する
    fn ctx_expr(
        &mut self,
        defining: &Rc<ClassDecl>,
        static_: bool,
        val: Option<&Node>,
    ) -> Result<String, String> {
        let saved = (self.cur_defining.clone(), self.cur_static, self.flat);
        self.cur_defining = Some(defining.clone());
        self.cur_static = static_;
        self.flat = true;
        let result = match val {
            Some(v) => self.expr(v),
            None => self.expr(&Node::Null),
        };
        self.cur_defining = saved.0;
        self.cur_static = saved.1;
        self.flat = saved.2;
        result
    }

    // 💡 collect_this_assigns は this.x 代入のフィールド名を集める（動的フィールド宣言用）
    fn collect_this_assigns(stmts: &[Node], seen: &mut HashSet<String>, out: &mut Vec<String>) {
        for s in stmts {
            match s {
                Node::Assign { target, .. } => {
                    if let Node::Member { obj, name } = target.as_ref() {
                        if let Node::Ident(id) = obj.as_ref() {
                            if id == "this" && seen.insert(name.clone()) {
                                out.push(name.clone());
                            }
                        }
                    }
                }
                Node::If { then, else_, .. } => {
                    Self::collect_this_assigns(then, seen, out);
                    Self::collect_this_assigns(else_, seen, out);
                }
                Node::While { body, .. } => Self::collect_this_assigns(body, seen, out),
                Node::For { body, .. } => Self::collect_this_assigns(body, seen, out),
                Node::Try {
                    body,
                    catch,
                    finally,
                    ..
                } => {
                    Self::collect_this_assigns(body, seen, out);
                    Self::collect_this_assigns(catch, seen, out);
                    Self::collect_this_assigns(finally, seen, out);
                }
                _ => {}
            }
        }
    }

    // 💡 chain_methods は継承チェーン上の全インスタンスメソッドを定義クラス付きで返す。
    // 平坦化で影に隠れた親メソッドも super 解決用コピーとして必要になる。
    fn chain_methods(&self, n: &Rc<ClassDecl>) -> Vec<MethodOrigin> {
        let mut out = Vec::new();
        for cls in class_chain_of(n, &self.classes) {
            for m in &cls.methods {
                if !m.static_ {
                    out.push(MethodOrigin {
                        fn_: m.clone(),
                        defining: cls.clone(),
                    });
                }
            }
        }
        out
    }

    // 💡 ruby_method_body は文脈付きで Ruby メソッド本体を生成する（async 含む）
    fn ruby_method_body(
        &mut self,
        defining: &Rc<ClassDecl>,
        static_: bool,
        m: &FnDecl,
    ) -> Result<(), String> {
        let saved = (self.cur_defining.clone(), self.cur_static, self.flat);
        self.cur_defining = Some(defining.clone());
        self.cur_static = static_;
        self.flat = true;
        let result = if m.async_ {
            self.ruby_async_body(&m.body)
        } else {
            self.block(&m.body)
        };
        self.cur_defining = saved.0;
        self.cur_static = saved.1;
        self.flat = saved.2;
        result
    }

    // 💡 php_method_body は文脈付きで PHP メソッド本体を生成する（async 含む）
    fn php_method_body(
        &mut self,
        defining: &Rc<ClassDecl>,
        static_: bool,
        m: &FnDecl,
    ) -> Result<(), String> {
        let saved = (self.cur_defining.clone(), self.cur_static, self.flat);
        self.cur_defining = Some(defining.clone());
        self.cur_static = static_;
        self.flat = true;
        let result = if m.async_ {
            self.php_async_body(&m.params, &m.body)
        } else {
            self.emit_php_globals(&m.params, &m.body);
            self.block(&m.body)
        };
        self.cur_defining = saved.0;
        self.cur_static = saved.1;
        self.flat = saved.2;
        result
    }

    // 💡 flat_class_stmt は静的/private/多重継承/宣言フィールドを含むクラスを
    // 継承平坦化して生成する。インスタンスメソッドは線形化順にコピーし、
    // 静的メンバーは定義クラスにだけ置いて参照をそちらへつなぐことで
    // 共有を保つ。private は定義クラス修飾名にすることで可視性を保つ。
    // 宣言フィールドは継承チェーン全体分をコンストラクタで init 本体より
    // 前に初期化し、init 本体は _uni_init に分けて super.init と分離する。
    fn flat_class_stmt(&mut self, n: &Rc<ClassDecl>) -> Result<(), String> {
        let n = n.clone();
        let methods = effective_methods_origin(&n, &self.classes);
        let mut init: Option<MethodOrigin> = None;
        let mut instance_methods: Vec<MethodOrigin> = Vec::new();
        for mo in &methods {
            if mo.fn_.name == "init" && !mo.fn_.static_ {
                init = Some(mo.clone());
                continue;
            }
            if !mo.fn_.static_ {
                instance_methods.push(mo.clone());
            }
        }
        if let Some(init) = &init {
            if init.fn_.async_ {
                return Err(format!(
                    "{}変換では async な init は未対応です",
                    self.target
                ));
            }
        }
        let own_static: Vec<Rc<FnDecl>> = n.methods.iter().filter(|m| m.static_).cloned().collect();
        let fields = field_init_order_of(&n, &self.classes);
        // 💡 動的フィールド（this.x 代入のみ）は宣言済み・メソッド名と衝突しない分だけ拾う
        let mut seen: HashSet<String> = HashSet::new();
        for fo in &fields {
            seen.insert(fo.field.name.clone());
        }
        for mo in &methods {
            seen.insert(mo.fn_.name.clone());
        }
        for f in &n.static_fields {
            seen.insert(f.name.clone());
        }
        let mut dynamic: Vec<String> = Vec::new();
        if let Some(init) = &init {
            Self::collect_this_assigns(&init.fn_.body, &mut seen, &mut dynamic);
        }
        for mo in &instance_methods {
            Self::collect_this_assigns(&mo.fn_.body, &mut seen, &mut dynamic);
        }
        let init_params: Vec<String> = match &init {
            Some(init) => init.fn_.params.clone(),
            None => Vec::new(),
        };
        let field_name = |fo: &FieldOrigin| {
            native_member_name(&fo.defining, &fo.field.name, &fo.field.visibility)
        };
        match self.target.as_str() {
            "python" => {
                self.line(&format!("class {}:", n.name));
                self.indent += 1;
                let mut emitted = false;
                if init.is_some() || !fields.is_empty() {
                    self.line(&format!("def __init__(self{}):", arg_suffix(&init_params)));
                    self.indent += 1;
                    for fo in &fields {
                        let v = self.ctx_expr(&fo.defining, false, fo.field.val.as_deref())?;
                        self.line(&format!("self.{} = {}", field_name(fo), v));
                    }
                    if init.is_some() {
                        self.line(&format!("self._uni_init({})", init_params.join(", ")));
                    }
                    self.indent -= 1;
                    emitted = true;
                }
                if let Some(init) = &init {
                    self.line(&format!("def _uni_init(self{}):", arg_suffix(&init_params)));
                    if init.fn_.body.is_empty() {
                        self.indent += 1;
                        self.line("pass");
                        self.indent -= 1;
                    } else {
                        self.ctx_block(&init.defining, false, &init.fn_.body)?;
                    }
                    emitted = true;
                }
                for m in &own_static {
                    self.line("@staticmethod");
                    let prefix = if m.async_ { "async def " } else { "def " };
                    self.line(&format!(
                        "{}{}({}):",
                        prefix,
                        native_member_name(&n, &m.name, &m.visibility),
                        m.params.join(", ")
                    ));
                    if m.body.is_empty() {
                        self.indent += 1;
                        self.line("pass");
                        self.indent -= 1;
                    } else {
                        self.ctx_block(&n, true, &m.body)?;
                    }
                    emitted = true;
                }
                for mo in &instance_methods {
                    let prefix = if mo.fn_.async_ { "async def " } else { "def " };
                    let name = native_member_name(&mo.defining, &mo.fn_.name, &mo.fn_.visibility);
                    self.line(&format!(
                        "{}{}(self{}):",
                        prefix,
                        name,
                        arg_suffix(&mo.fn_.params)
                    ));
                    if mo.fn_.body.is_empty() {
                        self.indent += 1;
                        self.line("pass");
                        self.indent -= 1;
                    } else {
                        self.ctx_block(&mo.defining, false, &mo.fn_.body)?;
                    }
                    emitted = true;
                }
                if !emitted {
                    self.line("pass");
                }
                self.indent -= 1;
            }
            "javascript" | "typescript" => {
                let is_ts = self.target == "typescript";
                let tp = if is_ts && !n.type_params.is_empty() {
                    format!("<{}>", n.type_params.join(", "))
                } else {
                    String::new()
                };
                let typed_params = |params: &[String]| -> String {
                    if !is_ts {
                        return params.join(", ");
                    }
                    params
                        .iter()
                        .map(|p| format!("{}: any", p))
                        .collect::<Vec<_>>()
                        .join(", ")
                };
                self.line(&format!("class {}{} {{", n.name, tp));
                self.indent += 1;
                for fo in &fields {
                    let v = self.ctx_expr(&fo.defining, false, fo.field.val.as_deref())?;
                    if is_ts {
                        self.line(&format!("{}: any = {};", field_name(fo), v));
                    } else {
                        self.line(&format!("{} = {};", field_name(fo), v));
                    }
                }
                if is_ts {
                    for d in &dynamic {
                        self.line(&format!("{}: any;", d));
                    }
                    for f in &n.static_fields {
                        self.line(&format!(
                            "static {}: any;",
                            native_member_name(&n, &f.name, &f.visibility)
                        ));
                    }
                }
                if let Some(init) = &init {
                    self.line(&format!("constructor({}) {{", typed_params(&init_params)));
                    self.indent += 1;
                    self.line(&format!("this._uni_init({});", init_params.join(", ")));
                    self.indent -= 1;
                    self.line("}");
                    self.line(&format!("_uni_init({}) {{", typed_params(&init_params)));
                    self.ctx_block(&init.defining, false, &init.fn_.body)?;
                    self.line("}");
                }
                for m in &own_static {
                    let prefix = if m.async_ { "static async " } else { "static " };
                    self.line(&format!(
                        "{}{}({}) {{",
                        prefix,
                        native_member_name(&n, &m.name, &m.visibility),
                        typed_params(&m.params)
                    ));
                    self.ctx_block(&n, true, &m.body)?;
                    self.line("}");
                }
                for mo in &instance_methods {
                    let prefix = if mo.fn_.async_ { "async " } else { "" };
                    let name = native_member_name(&mo.defining, &mo.fn_.name, &mo.fn_.visibility);
                    self.line(&format!(
                        "{}{}({}) {{",
                        prefix,
                        name,
                        typed_params(&mo.fn_.params)
                    ));
                    self.ctx_block(&mo.defining, false, &mo.fn_.body)?;
                    self.line("}");
                }
                self.indent -= 1;
                self.line("}");
            }
            "ruby" => {
                self.line(&format!("class {}", n.name));
                self.indent += 1;
                let mut attrs: Vec<String> = Vec::new();
                for fo in &fields {
                    if !fo.field.is_private() {
                        attrs.push(format!(":{}", fo.field.name));
                    }
                }
                for d in &dynamic {
                    attrs.push(format!(":{}", d));
                }
                if !attrs.is_empty() {
                    self.line(&format!("attr_accessor {}", attrs.join(", ")));
                }
                if init.is_some() || !fields.is_empty() {
                    self.line(&format!("def initialize({})", init_params.join(", ")));
                    self.indent += 1;
                    for fo in &fields {
                        let v = self.ctx_expr(&fo.defining, false, fo.field.val.as_deref())?;
                        self.line(&format!("@{} = {}", field_name(fo), v));
                    }
                    if init.is_some() {
                        self.line(&format!("_uni_init({})", init_params.join(", ")));
                    }
                    self.indent -= 1;
                    self.line("end");
                }
                if let Some(init) = &init {
                    self.line(&format!("def _uni_init({})", init_params.join(", ")));
                    self.ctx_block(&init.defining, false, &init.fn_.body)?;
                    self.line("end");
                }
                for m in &own_static {
                    self.line(&format!(
                        "def self.{}({})",
                        native_member_name(&n, &m.name, &m.visibility),
                        m.params.join(", ")
                    ));
                    self.ruby_method_body(&n, true, m)?;
                    self.line("end");
                }
                let mut privates: Vec<String> = Vec::new();
                for mo in &instance_methods {
                    let name = native_member_name(&mo.defining, &mo.fn_.name, &mo.fn_.visibility);
                    self.line(&format!("def {}({})", name, mo.fn_.params.join(", ")));
                    self.ruby_method_body(&mo.defining, false, &mo.fn_)?;
                    self.line("end");
                    if mo.fn_.is_private() {
                        privates.push(format!(":{}", name));
                    }
                }
                // 💡 super 解決用の定義クラス修飾コピー（影に隠れた親メソッド・init 含む）
                for mo in self.chain_methods(&n) {
                    let copy_name = format!("_uni_m_{}_{}", mo.defining.name, mo.fn_.name);
                    self.line(&format!("def {}({})", copy_name, mo.fn_.params.join(", ")));
                    self.ruby_method_body(&mo.defining, false, &mo.fn_)?;
                    self.line("end");
                    privates.push(format!(":{}", copy_name));
                }
                if !privates.is_empty() {
                    self.line(&format!("private {}", privates.join(", ")));
                }
                self.indent -= 1;
                self.line("end");
            }
            "php" => {
                let php_params = |params: &[String]| -> String {
                    params
                        .iter()
                        .map(|p| format!("${}", p))
                        .collect::<Vec<_>>()
                        .join(", ")
                };
                self.line(&format!("class {} {{", n.name));
                self.indent += 1;
                for fo in &fields {
                    self.line(&format!("public ${};", field_name(fo)));
                }
                for d in &dynamic {
                    self.line(&format!("public ${};", d));
                }
                for f in &n.static_fields {
                    self.line(&format!(
                        "public static ${};",
                        native_member_name(&n, &f.name, &f.visibility)
                    ));
                }
                if init.is_some() || !fields.is_empty() {
                    self.line(&format!(
                        "public function __construct({}) {{",
                        php_params(&init_params)
                    ));
                    self.indent += 1;
                    {
                        let init_exprs: Vec<Node> = fields
                            .iter()
                            .filter_map(|fo| {
                                fo.field
                                    .val
                                    .as_ref()
                                    .map(|v| Node::ExprStmt { val: v.clone() })
                            })
                            .collect();
                        let names = self.php_global_names(&init_params, &init_exprs);
                        if !names.is_empty() {
                            let parts: Vec<String> =
                                names.iter().map(|n| format!("${}", n)).collect();
                            self.line(&format!("global {};", parts.join(", ")));
                        }
                    }
                    for fo in &fields {
                        let v = self.ctx_expr(&fo.defining, false, fo.field.val.as_deref())?;
                        self.line(&format!("$this->{} = {};", field_name(fo), v));
                    }
                    if init.is_some() {
                        self.line(&format!("$this->_uni_init({});", php_params(&init_params)));
                    }
                    self.indent -= 1;
                    self.line("}");
                }
                if let Some(init) = &init {
                    self.line(&format!(
                        "public function _uni_init({}) {{",
                        php_params(&init_params)
                    ));
                    self.emit_php_globals(&init_params, &init.fn_.body);
                    self.ctx_block(&init.defining, false, &init.fn_.body)?;
                    self.line("}");
                }
                for m in &own_static {
                    self.line(&format!(
                        "public static function {}({}) {{",
                        native_member_name(&n, &m.name, &m.visibility),
                        php_params(&m.params)
                    ));
                    self.php_method_body(&n, true, m)?;
                    self.line("}");
                }
                for mo in &instance_methods {
                    let name = native_member_name(&mo.defining, &mo.fn_.name, &mo.fn_.visibility);
                    self.line(&format!(
                        "public function {}({}) {{",
                        name,
                        php_params(&mo.fn_.params)
                    ));
                    self.php_method_body(&mo.defining, false, &mo.fn_)?;
                    self.line("}");
                }
                // 💡 super 解決用の定義クラス修飾コピー（影に隠れた親メソッド・init 含む）
                for mo in self.chain_methods(&n) {
                    self.line(&format!(
                        "public function _uni_m_{}_{}({}) {{",
                        mo.defining.name,
                        mo.fn_.name,
                        php_params(&mo.fn_.params)
                    ));
                    self.php_method_body(&mo.defining, false, &mo.fn_)?;
                    self.line("}");
                }
                self.indent -= 1;
                self.line("}");
            }
            _ => {
                return Err(format!("{}変換ではクラスは未対応です", self.target));
            }
        }
        // 💡 静的フィールド初期化はクラス定義直後に置く（自クラスの静的
        // メソッド参照や任意の初期化子式を全ターゲットで通すため）。
        for f in &n.static_fields {
            let v = self.ctx_expr(&n, true, f.val.as_deref())?;
            let name = native_member_name(&n, &f.name, &f.visibility);
            match self.target.as_str() {
                "ruby" => {
                    self.line(&format!(
                        "{}.instance_variable_set(:@{}, {})",
                        n.name, name, v
                    ));
                }
                "php" => {
                    self.line(&format!("{}::${} = {};", n.name, name, v));
                }
                _ => {
                    let semi = self.semi();
                    self.line(&format!("{}.{} = {}{}", n.name, name, v, semi));
                }
            }
        }
        Ok(())
    }

    // 💡 try/catch/finally を出力する
    fn try_stmt(
        &mut self,
        body: &[Node],
        catch_var: &str,
        catch: &[Node],
        finally: &[Node],
        has_catch_flag: bool,
    ) -> Result<(), String> {
        let catch_var = if catch_var.is_empty() {
            "_e"
        } else {
            catch_var
        };
        let has_catch = has_catch_flag || !catch.is_empty();
        let has_finally = !finally.is_empty();
        match self.target.as_str() {
            "python" => {
                self.line("try:");
                self.block(body)?;
                if has_catch {
                    self.line("except Exception as _ex:");
                    self.indent += 1;
                    self.line(&format!(
                        "{} = _ex.args[0] if _ex.args else str(_ex)",
                        catch_var
                    ));
                    self.indent -= 1;
                    self.block(catch)?;
                }
                if has_finally {
                    self.line("finally:");
                    return self.block(finally);
                }
                return Ok(());
            }
            "ruby" => {
                self.line("begin");
                self.block(body)?;
                if has_catch {
                    self.line("rescue => _ex");
                    self.indent += 1;
                    self.line(&format!("{} = _ex.message", catch_var));
                    self.indent -= 1;
                    self.block(catch)?;
                }
                if has_finally {
                    self.line("ensure");
                    self.block(finally)?;
                }
                self.line("end");
            }
            "php" => {
                self.line("try {");
                self.block(body)?;
                if has_catch {
                    self.line("} catch (Throwable $_ex) {");
                    self.indent += 1;
                    self.line(&format!("${} = $_ex->getMessage();", catch_var));
                    self.indent -= 1;
                    self.block(catch)?;
                }
                if has_finally {
                    self.line("} finally {");
                    self.block(finally)?;
                }
                self.line("}");
            }
            "go" => {
                self.line("func() {");
                self.indent += 1;
                if has_finally {
                    self.line("defer func() {");
                    self.indent += 1;
                    self.block(finally)?;
                    self.indent -= 1;
                    self.line("}()");
                }
                if has_catch {
                    self.line("defer func() {");
                    self.indent += 1;
                    self.line("if _r := recover(); _r != nil {");
                    self.indent += 1;
                    self.line(&format!("var {} any = _r", catch_var));
                    self.line(&format!("_ = {}", catch_var));
                    self.block(catch)?;
                    self.indent -= 1;
                    self.line("}");
                    self.indent -= 1;
                    self.line("}()");
                }
                self.block(body)?;
                self.indent -= 1;
                self.line("}()");
            }
            _ => {
                self.line("try {");
                self.block(body)?;
                if has_catch {
                    self.line(&format!("}} catch ({}) {{", catch_var));
                    self.block(catch)?;
                }
                if has_finally {
                    self.line("} finally {");
                    self.block(finally)?;
                }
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
                    "go" => Ok(format!("uniAwait({})", v)),
                    "ruby" | "php" => Ok(format!("uni_await({})", v)),
                    _ => Err(format!(
                        "{}変換では非同期（async/await）は未対応です",
                        self.target
                    )),
                }
            }
            Node::Num(v) => {
                let s = format_float_g(*v);
                if self.target == "go"
                    && !s.contains('.')
                    && !s.contains('e')
                    && !s.contains("Inf")
                    && !s.contains("NaN")
                {
                    Ok(format!("{}.0", s))
                } else {
                    Ok(s)
                }
            }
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
                "php" => Ok("null".to_string()),
                "go" => Ok("nil".to_string()),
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
                if self.target == "php" {
                    // 💡 PHP の辞書は連想配列 ["k" => v]（{} は構文エラーになる）
                    if keys.len() == 1 && keys[0] == crate::transform::BOX_KEY {
                        return Ok(format!("new ArrayObject([{}])", parts.join(", ")));
                    }
                    return Ok(format!("[{}]", parts.join(", ")));
                }
                Ok(format!("{{{}}}", parts.join(", ")))
            }
            Node::Index { obj, idx } => {
                let o = self.obj_expr(obj)?;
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
                if op == "+" {
                    // 💡 文字列連結の整形をインタプリタへ合わせる（PHP の + は
                    // 💡 連結にならず、他言語も真偽値・リスト等の表示が異なる）
                    match self.target.as_str() {
                        "python" | "ruby" | "php" => {
                            return Ok(format!("uni_add({}, {})", l, r));
                        }
                        "javascript" | "typescript" => {
                            return Ok(format!("uniAdd({}, {})", l, r));
                        }
                        _ => {}
                    }
                }
                Ok(format!("({} {} {})", l, op, r))
            }
            Node::Member { obj, name } => {
                // 💡 ClassName.field は定義クラスの静的フィールド参照にする
                if let Some(cls) = self.class_ref(obj) {
                    if let Some((defining, f)) = resolve_static_field(&cls, name, &self.classes) {
                        return Ok(self.static_access(&defining, &f));
                    }
                }
                // 💡 定義クラスのメソッド内からの private フィールド参照は修飾名へ
                let cur = self.cur_defining.clone();
                if is_private_field_of(cur.as_ref(), name) {
                    let defining = cur.unwrap();
                    let member = private_member_name(&defining, name);
                    if self.target == "ruby" {
                        if let Node::Ident(id) = obj.as_ref() {
                            if id == "this" {
                                return Ok(format!("@{}", member));
                            }
                        }
                        let o = self.obj_expr(obj)?;
                        return Ok(format!("{}.instance_variable_get(:@{})", o, member));
                    }
                    let o = self.obj_expr(obj)?;
                    if self.target == "php" {
                        return Ok(format!("{}->{}", o, member));
                    }
                    return Ok(format!("{}.{}", o, member));
                }
                if self.target == "ruby" {
                    if let Node::Ident(id) = obj.as_ref() {
                        if id == "this" {
                            return Ok(format!("@{}", name));
                        }
                    }
                }
                let o = self.obj_expr(obj)?;
                if self.target == "php" {
                    return Ok(format!("{}->{}", o, name));
                }
                Ok(format!("{}.{}", o, name))
            }
            Node::MethodCall {
                obj, name, args, ..
            } => {
                let mut parts = Vec::new();
                for a in args {
                    parts.push(self.expr(a)?);
                }
                let joined = parts.join(", ");
                if let Node::Ident(id) = obj.as_ref() {
                    if id == "super" {
                        // 💡 平坦化生成（と Ruby）では第一親の定義へ直接つなぐ。
                        // super は第一親のみで、多重継承の他親 init は自動実行しない。
                        if (self.flat || self.target == "ruby") && self.cur_defining.is_some() {
                            return self.super_call(name, &parts);
                        }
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
                                let name = if name == "init" { "__construct" } else { name };
                                Ok(format!("parent::{}({})", name, joined))
                            }
                            _ => Err(format!("{}変換では super は未対応です", self.target)),
                        };
                    }
                }
                // 💡 ClassName.method() は定義クラスの静的メソッド呼び出しにする
                if let Some(cls) = self.class_ref(obj) {
                    if let Some((defining, m)) = resolve_static_method(&cls, name, &self.classes) {
                        if m.static_ {
                            return Ok(self.static_call(&defining, &m, &parts));
                        }
                    }
                }
                let o = self.obj_expr(obj)?;
                // 💡 定義クラスのメソッド内からの private 呼び出しは修飾名へ
                if name != "init" && is_private_method_of(self.cur_defining.as_ref(), name) {
                    let defining = self.cur_defining.clone().unwrap();
                    let member = private_member_name(&defining, name);
                    return match self.target.as_str() {
                        "ruby" => Ok(format!("{}.send(:{}{})", o, member, arg_suffix(&parts))),
                        "php" => Ok(format!("{}->{}({})", o, member, joined)),
                        _ => Ok(format!("{}.{}({})", o, member, joined)),
                    };
                }
                // 💡 平坦化生成では init 本体を _uni_init に分ける
                if name == "init" && self.flat && self.cur_defining.is_some() {
                    if self.target == "php" {
                        return Ok(format!("{}->_uni_init({})", o, joined));
                    }
                    return Ok(format!("{}._uni_init({})", o, joined));
                }
                if self.target == "php" {
                    return Ok(format!("{}->{}({})", o, name, joined));
                }
                Ok(format!("{}.{}({})", o, name, joined))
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
        // 💡 Go 生成では型付け引数へ変換する（検査ヘルパー自体は除く）
        if self.target == "go" && name != "uniCheckType" {
            if let Some(info) = &self.info {
                let vars = self.vars.clone();
                if name == "__callMethod" && args.len() >= 2 {
                    if let Node::Str(method) = &args[1] {
                        let param_types = info.method_param_types(&args[0], method, &vars, "go");
                        for (i, typed) in param_types.iter().enumerate() {
                            if i + 2 < parts.len() && !typed.is_empty() {
                                let converted =
                                    self.convert_go(&args[i + 2], &parts[i + 2].clone(), typed);
                                parts[i + 2] = converted;
                            }
                        }
                    }
                } else {
                    let param_types = info.call_param_types_for_call(name, &[], args, &vars, "go");
                    let offset = if param_types.len() == args.len() + 1 {
                        1
                    } else {
                        0
                    };
                    for (i, arg) in args.iter().enumerate() {
                        if i + offset < param_types.len() {
                            let typed = param_types[i + offset].clone();
                            if !typed.is_empty() {
                                let converted = self.convert_go(arg, &parts[i].clone(), &typed);
                                parts[i] = converted;
                            }
                        }
                    }
                }
            }
        }
        let joined = parts.join(", ");
        if name == "__callMethod" && self.target == "go" {
            return Ok(format!("uniCallMethod({})", joined));
        }
        match name {
            "print" => match self.target.as_str() {
                "python" | "ruby" | "php" => return Ok(format!("uni_print({})", joined)),
                "javascript" | "typescript" | "go" => {
                    return Ok(format!("uniPrint({})", joined))
                }
                _ => {}
            },
            "len" => match self.target.as_str() {
                "python" | "ruby" | "php" => return Ok(format!("uni_len({})", joined)),
                "javascript" | "typescript" | "go" => {
                    return Ok(format!("uniLen({})", joined))
                }
                _ => {}
            },
            "range" => match self.target.as_str() {
                "python" => return Ok(format!("list(range({}))", joined)),
                "javascript" | "typescript" => {
                    return Ok(format!("Array.from({{length: {}}}, (_, i) => i)", parts[0]))
                }
                "ruby" => return Ok(format!("(0...{}).to_a", parts[0])),
                "php" => return Ok(format!("range(0, {} - 1)", parts[0])),
                "go" => return Ok(format!("uniRange({})", joined)),
                _ => {}
            },
            "str" => match self.target.as_str() {
                "python" | "ruby" | "php" => return Ok(format!("uni_str({})", joined)),
                "javascript" | "typescript" | "go" => {
                    return Ok(format!("uniStr({})", joined))
                }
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
                "php" => return Ok(format!("array_merge({}, [{}])", parts[0], parts[1])),
                "go" => return Ok(format!("append(uniList({}), {})", parts[0], parts[1])),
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

// 💡 sig_param はシグネチャの i 番目の引数型を返す（無ければ空）
fn sig_param(sig: &FnSig, i: usize) -> String {
    sig.param_types.get(i).cloned().unwrap_or_default()
}

// 💡 go_type_name は UniLang 型を Go の型名へ変換する
fn go_type_name(t: &str, type_params: &[String]) -> String {
    let t = normalize_type(t);
    if type_params.contains(&t) {
        return t;
    }
    let (base, _) = type_base_args(&t);
    match base.as_str() {
        "int" | "float" => "float64".to_string(),
        "string" => "string".to_string(),
        "bool" => "bool".to_string(),
        "list" => "[]any".to_string(),
        "dict" => "map[string]any".to_string(),
        _ => "map[string]any".to_string(),
    }
}

// 💡 ts_type_name は UniLang 型を TypeScript の型名へ変換する
fn ts_type_name(t: &str) -> String {
    let t = normalize_type(t);
    if t.is_empty() || t == "unknown" || t == "any" {
        return "any".to_string();
    }
    let (base, args) = type_base_args(&t);
    match base.as_str() {
        "int" | "float" => "number".to_string(),
        "string" => "string".to_string(),
        "bool" => "boolean".to_string(),
        "null" => "null".to_string(),
        "void" => "void".to_string(),
        "unknown" => "unknown".to_string(),
        "any" => "any".to_string(),
        "list" => {
            if args.is_empty() {
                "any[]".to_string()
            } else {
                format!("{}[]", ts_type_name(&args[0]))
            }
        }
        "dict" => {
            if args.len() >= 2 {
                format!("Record<string, {}>", ts_type_name(&args[1]))
            } else {
                "Record<string, any>".to_string()
            }
        }
        _ => {
            if args.is_empty() {
                base
            } else {
                let parts: Vec<String> = args.iter().map(|a| ts_type_name(a)).collect();
                format!("{}<{}>", base, parts.join(", "))
            }
        }
    }
}

// 💡 cast_go_expr は式を Go の型へキャストする
fn cast_go_expr(expr: &str, typed: &str, type_params: &[String]) -> String {
    if typed.is_empty() {
        return expr.to_string();
    }
    format!("{}.({})", expr, go_type_name(typed, type_params))
}

impl Gen {
    // 💡 convert_go は式を型付け型の値として使える形へ変換する
    fn convert_go(&self, node: &Node, expr: &str, want: &str) -> String {
        let Some(info) = &self.info else {
            return expr.to_string();
        };
        if want.is_empty() {
            return expr.to_string();
        }
        if type_contains_param(want, &info.all_type_params())
            && !self.type_params.contains(&normalize_type(want))
        {
            let (base, _) = type_base_args(want);
            if !info.classes.contains_key(&base) && !crate::genruntime::builtin_type(&base) {
                return expr.to_string();
            }
        }
        match node {
            Node::Null => {
                // 💡 nil.(map[string]any) は不正なため型付き nil にする
                return format!("{}(nil)", go_type_name(want, &[]));
            }
            Node::Num(_) | Node::Str(_) | Node::Bool(_) | Node::List(_) | Node::Dict { .. } => {
                return expr.to_string();
            }
            Node::Ident(name) => {
                if let Some(typed) = self.vars.get(name) {
                    if !typed.is_empty() {
                        return expr.to_string();
                    }
                }
            }
            Node::Call { name, .. } => {
                if name == "uniCheckType" {
                    return cast_go_expr(expr, want, &self.type_params);
                }
                if let Some(fn_decl) = info.fns.get(name) {
                    let sig = info.signature_for(fn_decl, "go");
                    if !sig.return_type.is_empty() && !fn_decl.async_ {
                        return expr.to_string();
                    }
                }
                if info.classes.contains_key(name) {
                    return expr.to_string();
                }
            }
            _ => {}
        }
        cast_go_expr(expr, want, &self.type_params)
    }

    // 💡 typed_let_type は let 変数を型付けする場合の型を返す
    fn typed_let_type(&self, name: &str, type_annot: &str, global: bool) -> String {
        if self.target != "go" && self.target != "typescript" {
            return String::new();
        }
        let Some(info) = &self.info else {
            return String::new();
        };
        if name == "_this" && self.qual.ends_with(".init") {
            return self.qual.trim_end_matches(".init").to_string();
        }
        if !type_annot.is_empty() {
            if info.target_eligible(&self.target, type_annot, &self.type_params, true) {
                return type_annot.to_string();
            }
            return String::new();
        }
        if global {
            // 💡 静的フィールド用でなければトップ変数候補へフォールバックする（Go版と同じ）
            let t = info.global_type_for(name, &self.target);
            if !t.is_empty() {
                return t;
            }
        }
        info.local_type_for(&self.qual, name, &self.target, &self.type_params)
    }
}
