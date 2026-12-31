// 📌 構文解析
use crate::ast::{ClassDecl, FnDecl, InstanceField, Node, Program, StaticField};
use crate::lexer::{lex, Token};
use std::rc::Rc;

// 💡 パーサの状態（トークン列と現在位置）
struct Parser {
    toks: Vec<Token>,
    pos: usize,
    temp: usize,
}

// 💡 Go の %q（文字列用）に合わせた引用形式にする
fn quote_str(s: &str) -> String {
    let mut out = String::from("\"");
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\t' => out.push_str("\\t"),
            '\r' => out.push_str("\\r"),
            _ if c.is_control() => {
                let n = c as u32;
                if n < 0x80 {
                    out.push_str(&format!("\\x{:02x}", n));
                } else if n <= 0xffff {
                    out.push_str(&format!("\\u{:04x}", n));
                } else {
                    out.push_str(&format!("\\U{:08x}", n));
                }
            }
            _ => out.push(c),
        }
    }
    out.push('"');
    out
}

// 💡 ソースを解析して Program を返す
pub fn parse(src: &str) -> Result<Program, String> {
    let toks = lex(src)?;
    let mut p = Parser {
        toks,
        pos: 0,
        temp: 0,
    };
    let mut prog = Program { stmts: Vec::new() };
    while p.peek().kind != "eof" {
        if p.accept(";") {
            continue;
        }
        let s = p.stmt()?;
        prog.stmts.push(s);
    }
    Ok(prog)
}

impl Parser {
    // 💡 現在のトークンを覗く（末尾を超えたら eof を返す）
    #[inline]
    fn peek(&self) -> &Token {
        if self.pos < self.toks.len() {
            &self.toks[self.pos]
        } else {
            &self.toks[self.toks.len() - 1]
        }
    }

    // 💡 現在のトークンを消費して返す（末尾を超えたら eof を返す）
    fn next(&mut self) -> Token {
        let t = self.peek().clone();
        self.pos += 1;
        t
    }

    // 💡 テキストが一致したら消費する（kind は見ない、eof は除く）
    fn accept(&mut self, s: &str) -> bool {
        let t = self.peek();
        if t.text == s && t.kind != "eof" {
            self.pos += 1;
            return true;
        }
        false
    }

    // 💡 テキストが一致しなければエラーにする
    fn expect(&mut self, s: &str) -> Result<(), String> {
        if !self.accept(s) {
            return Err(format!(
                "{}行目: {} が必要です（実際は {}）",
                self.peek().line,
                quote_str(s),
                quote_str(&self.peek().text)
            ));
        }
        Ok(())
    }

    // 💡 { ... } のブロックを読む
    fn block(&mut self) -> Result<Vec<Node>, String> {
        self.expect("{")?;
        let mut stmts: Vec<Node> = Vec::new();
        while !self.accept("}") {
            if self.peek().kind == "eof" {
                return Err("ブロックが閉じていません".to_string());
            }
            if self.accept(";") {
                continue;
            }
            let s = self.stmt()?;
            stmts.push(s);
        }
        Ok(stmts)
    }

    // 💡 文を1つ読む
    fn stmt(&mut self) -> Result<Node, String> {
        let t = self.peek();
        let t_line = t.line;
        // 💡 ラムダ式文（fn(x) => ... / async lambda(x) ...）は式文として読む
        let tok_at = |i: usize| -> &str { self.toks.get(i).map(|x| x.text.as_str()).unwrap_or("") };
        if t.text == "lambda"
            || (t.text == "fn" && tok_at(self.pos + 1) == "(")
            || (t.text == "async"
                && (tok_at(self.pos + 1) == "lambda"
                    || (tok_at(self.pos + 1) == "fn" && tok_at(self.pos + 2) == "(")))
        {
            let e = self.expr()?;
            return Ok(Node::ExprStmt { val: Box::new(e) });
        }
        match t.text.as_str() {
            "let" => {
                self.next();
                let name = self.next();
                if name.kind != "ident" {
                    return Err(format!("{}行目: 変数名が必要です", name.line));
                }
                let typ = self.opt_type_annot()?;
                self.expect("=")?;
                let v = self.expr()?;
                Ok(Node::Let {
                    name: name.text,
                    val: Box::new(v),
                    type_: typ,
                    global: false,
                })
            }
            "if" => {
                self.next();
                let cond = self.expr()?;
                let then = self.block()?;
                let mut els: Vec<Node> = Vec::new();
                if self.accept("else") {
                    if self.peek().text == "if" {
                        let s = self.stmt()?;
                        els = vec![s];
                    } else {
                        els = self.block()?;
                    }
                }
                Ok(Node::If {
                    cond: Box::new(cond),
                    then,
                    else_: els,
                })
            }
            "while" => {
                self.next();
                let cond = self.expr()?;
                let body = self.block()?;
                Ok(Node::While {
                    cond: Box::new(cond),
                    body,
                })
            }
            "for" => {
                self.next();
                let name = self.next();
                self.expect("in")?;
                let iter = self.expr()?;
                let body = self.block()?;
                Ok(Node::For {
                    var: name.text,
                    iter: Box::new(iter),
                    body,
                })
            }
            "fn" | "async" | "static" | "private" | "public" => {
                let mods = self.modifiers()?;
                if self.peek().text != "fn" {
                    return Err(format!(
                        "{}行目: async/static/private/public は fn の前にのみ書けます",
                        t_line
                    ));
                }
                // 💡 クラスメンバーは class_member 経由で読むため、ここでの static/private はクラス外
                if mods.static_ || mods.visibility == "private" {
                    return Err(format!(
                        "{}行目: static/private はクラス内でのみ書けます",
                        t_line
                    ));
                }
                let f = self.fn_decl(mods)?;
                Ok(Node::Fn(Rc::new(f)))
            }
            "return" => {
                self.next();
                if self.peek().text == "}" || self.peek().text == ";" {
                    return Ok(Node::Return {
                        val: Some(Box::new(Node::Null)),
                    });
                }
                let v = self.expr()?;
                Ok(Node::Return {
                    val: Some(Box::new(v)),
                })
            }
            "class" | "struct" => {
                self.next();
                let name = self.next();
                if name.kind != "ident" {
                    return Err(format!("{}行目: クラス名が必要です", name.line));
                }
                let type_params = self.type_params()?;
                let mut cls = ClassDecl {
                    name: name.text,
                    type_params,
                    ..Default::default()
                };
                if self.accept("extends") {
                    // 💡 多重継承: extends A, B<T> のようにカンマ区切りで複数書ける
                    loop {
                        let parent = self.next();
                        if parent.kind != "ident" {
                            return Err(format!("{}行目: 親クラス名が必要です", parent.line));
                        }
                        cls.parents.push(parent.text);
                        let args = self.type_args()?;
                        cls.parent_type_args.push(args);
                        if !self.accept(",") {
                            break;
                        }
                    }
                    cls.parent = cls.parents[0].clone();
                }
                self.expect("{")?;
                while !self.accept("}") {
                    if self.peek().kind == "eof" {
                        return Err("クラスが閉じていません".to_string());
                    }
                    if self.accept(";") {
                        continue;
                    }
                    self.class_member(&mut cls)?;
                }
                Ok(Node::Class(Rc::new(cls)))
            }
            "switch" | "match" | "when" => self.switch_stmt(),
            "try" => {
                self.next();
                let body = self.block()?;
                let mut has_catch = false;
                let mut var_name = String::new();
                let mut catch_body: Vec<Node> = Vec::new();
                if self.accept("catch") {
                    has_catch = true;
                    if self.peek().kind == "ident" {
                        var_name = self.next().text;
                    }
                    catch_body = self.block()?;
                }
                let mut finally: Vec<Node> = Vec::new();
                let mut has_finally = false;
                if self.accept("finally") {
                    has_finally = true;
                    finally = self.block()?;
                }
                if !has_catch && !has_finally {
                    return Err(format!(
                        "{}行目: try には catch か finally が必要です",
                        t_line
                    ));
                }
                Ok(Node::Try {
                    body,
                    catch_var: var_name,
                    catch: catch_body,
                    finally,
                    has_catch,
                })
            }
            "throw" => {
                self.next();
                let v = self.expr()?;
                Ok(Node::Throw(Box::new(v)))
            }
            "break" => {
                self.next();
                Ok(Node::Break)
            }
            "continue" => {
                self.next();
                Ok(Node::Continue)
            }
            _ => {
                // 💡 代入か式文か
                let e = self.expr()?;
                if self.accept("=") {
                    let v = self.expr()?;
                    match e {
                        Node::Ident(_) | Node::Index { .. } | Node::Member { .. } => {
                            return Ok(Node::Assign {
                                target: Box::new(e),
                                val: Box::new(v),
                            });
                        }
                        _ => {
                            return Err(format!("{}行目: 代入先が不正です", t_line));
                        }
                    }
                }
                Ok(Node::ExprStmt { val: Box::new(e) })
            }
        }
    }

    // 💡 式を読む（最下位の優先順位から）
    fn expr(&mut self) -> Result<Node, String> {
        self.or()
    }

    // 💡 左結合の二項演算を共通処理する
    fn binary(
        &mut self,
        next: fn(&mut Parser) -> Result<Node, String>,
        ops: &[&str],
    ) -> Result<Node, String> {
        let mut l = next(self)?;
        loop {
            let mut matched = false;
            for op in ops {
                if self.peek().text == *op {
                    self.next();
                    let r = next(self)?;
                    l = Node::Binary {
                        op: op.to_string(),
                        l: Box::new(l),
                        r: Box::new(r),
                    };
                    matched = true;
                    break;
                }
            }
            if !matched {
                return Ok(l);
            }
        }
    }

    // 💡 論理和
    fn or(&mut self) -> Result<Node, String> {
        self.binary(Parser::and, &["||"])
    }

    // 💡 論理積
    fn and(&mut self) -> Result<Node, String> {
        self.binary(Parser::cmp, &["&&"])
    }

    // 💡 比較
    fn cmp(&mut self) -> Result<Node, String> {
        self.binary(Parser::add, &["==", "!=", "<", "<=", ">", ">="])
    }

    // 💡 加減
    fn add(&mut self) -> Result<Node, String> {
        self.binary(Parser::mul, &["+", "-"])
    }

    // 💡 乗除・剰余
    fn mul(&mut self) -> Result<Node, String> {
        self.binary(Parser::unary, &["*", "/", "%"])
    }

    // 💡 前置単項演算（await / - / !）
    fn unary(&mut self) -> Result<Node, String> {
        if self.accept("await") {
            let v = self.unary()?;
            return Ok(Node::Await(Box::new(v)));
        }
        if self.accept("-") {
            let v = self.unary()?;
            return Ok(Node::Unary {
                op: "-".to_string(),
                v: Box::new(v),
            });
        }
        if self.accept("!") {
            let v = self.unary()?;
            return Ok(Node::Unary {
                op: "!".to_string(),
                v: Box::new(v),
            });
        }
        self.postfix()
    }

    // 💡 後置（インデックス・メンバー・メソッド呼び出し）
    fn postfix(&mut self) -> Result<Node, String> {
        let mut e = self.primary()?;
        loop {
            if self.accept("(") {
                let args = self.call_args()?;
                e = Node::CallExpr {
                    fn_: Box::new(e),
                    args,
                };
                continue;
            }
            if self.accept("[") {
                let idx = self.expr()?;
                self.expect("]")?;
                e = Node::Index {
                    obj: Box::new(e),
                    idx: Box::new(idx),
                };
                continue;
            }
            if self.accept(".") {
                let name = self.next();
                if name.kind != "ident" && name.kind != "kw" {
                    return Err(format!("{}行目: メンバー名が必要です", name.line));
                }
                let mut type_args: Vec<String> = Vec::new();
                if self.peek().text == "<" {
                    let save = self.pos;
                    match self.type_args() {
                        Ok(ta) if self.peek().text == "(" => {
                            type_args = ta;
                        }
                        _ => {
                            self.pos = save;
                        }
                    }
                }
                if self.accept("(") {
                    let args = self.call_args()?;
                    e = Node::MethodCall {
                        obj: Box::new(e),
                        name: name.text,
                        args,
                        type_args,
                    };
                } else {
                    e = Node::Member {
                        obj: Box::new(e),
                        name: name.text,
                    };
                }
                continue;
            }
            break;
        }
        Ok(e)
    }

    // 💡 一次式（リテラル・識別子・括弧・リスト・辞書）
    fn primary(&mut self) -> Result<Node, String> {
        let t = self.next();
        match t.kind {
            "num" => Ok(Node::Num(t.num)),
            "str" => Ok(Node::Str(t.text)),
            "kw" => match t.text.as_str() {
                "lambda" | "fn" => {
                    self.pos -= 1;
                    self.lambda_expr(false)
                }
                "async" => {
                    if self.peek().text == "lambda" || self.peek().text == "fn" {
                        self.lambda_expr(true)
                    } else {
                        Err(format!(
                            "{}行目: async の後には lambda / fn が必要です",
                            t.line
                        ))
                    }
                }
                "true" => Ok(Node::Bool(true)),
                "false" => Ok(Node::Bool(false)),
                "null" => Ok(Node::Null),
                "this" => Ok(Node::Ident("this".to_string())),
                "super" => Ok(Node::Ident("super".to_string())),
                _ => Err(format!(
                    "{}行目: 式が不正です: {}",
                    t.line,
                    quote_str(&t.text)
                )),
            },
            "ident" => {
                let mut type_args: Vec<String> = Vec::new();
                if self.peek().text == "<" {
                    let save = self.pos;
                    match self.type_args() {
                        Ok(ta) if self.peek().text == "(" => {
                            // 💡 型引数は実行時消去だが検査用に保持する
                            type_args = ta;
                        }
                        _ => {
                            self.pos = save;
                        }
                    }
                }
                if self.accept("(") {
                    let args = self.call_args()?;
                    return Ok(Node::Call {
                        name: t.text,
                        args,
                        type_args,
                    });
                }
                Ok(Node::Ident(t.text))
            }
            "sym" => match t.text.as_str() {
                "(" => {
                    let e = self.expr()?;
                    self.expect(")")?;
                    Ok(e)
                }
                "[" => {
                    let mut elems: Vec<Node> = Vec::new();
                    if !self.accept("]") {
                        loop {
                            let e = self.expr()?;
                            elems.push(e);
                            if self.accept("]") {
                                break;
                            }
                            self.expect(",")?;
                        }
                    }
                    Ok(Node::List(elems))
                }
                "{" => {
                    let mut keys: Vec<String> = Vec::new();
                    let mut vals: Vec<Node> = Vec::new();
                    if !self.accept("}") {
                        loop {
                            let k = self.next();
                            if k.kind != "str" && k.kind != "ident" {
                                return Err(format!("{}行目: 辞書のキーが不正です", k.line));
                            }
                            self.expect(":")?;
                            let v = self.expr()?;
                            keys.push(k.text);
                            vals.push(v);
                            if self.accept("}") {
                                break;
                            }
                            self.expect(",")?;
                        }
                    }
                    Ok(Node::Dict { keys, vals })
                }
                _ => Err(format!(
                    "{}行目: 式が不正です: {}",
                    t.line,
                    quote_str(&t.text)
                )),
            },
            _ => Err(format!(
                "{}行目: 式が不正です: {}",
                t.line,
                quote_str(&t.text)
            )),
        }
    }

    // 💡 type_params は <T, U> 形式の型パラメータ宣言を読む（無ければ空）
    fn type_params(&mut self) -> Result<Vec<String>, String> {
        if !self.accept("<") {
            return Ok(Vec::new());
        }
        let mut out: Vec<String> = Vec::new();
        loop {
            let t = self.next();
            if t.kind != "ident" {
                return Err(format!("{}行目: 型パラメータ名が必要です", t.line));
            }
            out.push(t.text);
            if self.accept(">") {
                return Ok(out);
            }
            self.expect(",")?;
        }
    }

    // 💡 type_args は <int, list<string>> 形式の型引数を読む（実行時消去、検査用に保持）
    fn type_args(&mut self) -> Result<Vec<String>, String> {
        if !self.accept("<") {
            return Ok(Vec::new());
        }
        let mut out: Vec<String> = Vec::new();
        loop {
            let tn = self.type_name()?;
            out.push(tn);
            if self.accept(">") {
                return Ok(out);
            }
            self.expect(",")?;
        }
    }

    // 💡 type_name は int / string / list<int> / Box<string> 等の型名を1つ読む
    fn type_name(&mut self) -> Result<String, String> {
        let t = self.next();
        if t.kind != "ident" && t.kind != "kw" {
            return Err(format!("{}行目: 型名が必要です", t.line));
        }
        if self.peek().text == "<" {
            let inner = self.type_args()?;
            return Ok(format!("{}<{}>", t.text, inner.join(",")));
        }
        Ok(t.text)
    }

    // 💡 opt_type_annot は : 型名 形式の任意の型注釈を読む（無ければ ""）
    fn opt_type_annot(&mut self) -> Result<String, String> {
        if !self.accept(":") {
            return Ok(String::new());
        }
        self.type_name()
    }

    // 💡 call_args は開き括弧の直後から閉じ括弧までの引数列を読む
    fn call_args(&mut self) -> Result<Vec<Node>, String> {
        let mut args: Vec<Node> = Vec::new();
        if self.accept(")") {
            return Ok(args);
        }
        loop {
            let a = self.expr()?;
            args.push(a);
            if self.accept(")") {
                return Ok(args);
            }
            self.expect(",")?;
        }
    }

    // 💡 modifiers は async/static/private/public を順不同で読む
    fn modifiers(&mut self) -> Result<FnModifiers, String> {
        let mut m = FnModifiers::default();
        loop {
            let t = self.peek();
            match t.text.as_str() {
                "async" => {
                    if m.async_ {
                        return Err(format!("{}行目: async が重複しています", t.line));
                    }
                    m.async_ = true;
                }
                "static" => {
                    if m.static_ {
                        return Err(format!("{}行目: static が重複しています", t.line));
                    }
                    m.static_ = true;
                }
                "private" | "public" => {
                    if !m.visibility.is_empty() {
                        return Err(format!(
                            "{}行目: private/public はどちらか一方のみ書けます",
                            t.line
                        ));
                    }
                    m.visibility = t.text.clone();
                }
                _ => return Ok(m),
            }
            self.next();
        }
    }

    // 💡 fn_decl は修飾子の直後（fn の位置）から関数宣言を読む
    fn fn_decl(&mut self, mods: FnModifiers) -> Result<FnDecl, String> {
        self.expect("fn")?;
        let name = self.next();
        if name.kind != "ident" {
            return Err(format!("{}行目: 関数名が必要です", name.line));
        }
        let type_params = self.type_params()?;
        self.expect("(")?;
        let mut params: Vec<String> = Vec::new();
        let mut param_types: Vec<String> = Vec::new();
        if !self.accept(")") {
            loop {
                let pt = self.next();
                if pt.kind != "ident" {
                    return Err(format!("{}行目: 引数名が必要です", pt.line));
                }
                params.push(pt.text);
                let typ = self.opt_type_annot()?;
                param_types.push(typ);
                if self.accept(")") {
                    break;
                }
                self.expect(",")?;
            }
        }
        let ret_type = self.opt_type_annot()?;
        let body = self.block()?;
        Ok(FnDecl {
            name: name.text,
            params,
            body,
            async_: mods.async_,
            type_params,
            static_: mods.static_,
            visibility: mods.visibility,
            param_types,
            return_type: ret_type,
            defining_class: String::new(),
        })
    }

    // 💡 class_member はクラス内のメンバー（fn / let）を1件読んで cls へ追加する
    fn class_member(&mut self, cls: &mut ClassDecl) -> Result<(), String> {
        let t_line = self.peek().line;
        let mods = self.modifiers()?;
        if self.peek().text == "let" {
            if mods.async_ {
                return Err(format!("{}行目: フィールドに async は書けません", t_line));
            }
            self.next(); // 💡 let を消費する
            let name = self.next();
            if name.kind != "ident" {
                return Err(format!("{}行目: フィールド名が必要です", name.line));
            }
            let typ = self.opt_type_annot()?;
            if mods.static_ {
                // 💡 静的フィールドは初期値必須（クラス定義時に評価する）
                self.expect("=")?;
                let v = self.expr()?;
                cls.static_fields.push(Rc::new(StaticField {
                    name: name.text,
                    val: Some(Box::new(v)),
                    visibility: mods.visibility,
                    type_: typ,
                }));
                return Ok(());
            }
            // 💡 インスタンスフィールドは初期値任意（無ければ null）
            let v = if self.accept("=") {
                Some(Box::new(self.expr()?))
            } else {
                None
            };
            cls.fields.push(Rc::new(InstanceField {
                name: name.text,
                val: v,
                visibility: mods.visibility,
                type_: typ,
            }));
            return Ok(());
        }
        if self.peek().text != "fn" {
            return Err(format!(
                "{}行目: クラス内には fn と let のみ書けます",
                t_line
            ));
        }
        let f = self.fn_decl(mods)?;
        if f.static_ && f.name == "init" {
            return Err(format!("{}行目: init は static にできません", t_line));
        }
        cls.methods.push(Rc::new(f));
        Ok(())
    }
    // 💡 switch_stmt は switch/match/when を一時変数＋if 連鎖へ展開する。
    // 書式: switch 式 { case 値 { ... } case 値, 値 { ... } default { ... } }
    // match/when は case の代わりに 値 => { ... } / _ => { ... } も書ける。
    fn switch_stmt(&mut self) -> Result<Node, String> {
        self.next();
        let subject = self.expr()?;
        self.expect("{")?;
        self.temp += 1;
        let tmp = format!("__switch{}", self.temp);
        struct Arm {
            vals: Vec<Node>,
            body: Vec<Node>,
            def: bool,
        }
        let mut arms: Vec<Arm> = Vec::new();
        while !self.accept("}") {
            if self.peek().kind == "eof" {
                return Err("switch が閉じていません".to_string());
            }
            if self.accept(";") {
                continue;
            }
            let mut a = Arm {
                vals: Vec::new(),
                body: Vec::new(),
                def: false,
            };
            if self.accept("case") || self.accept("when") {
                loop {
                    let v = self.expr()?;
                    a.vals.push(v);
                    if !self.accept(",") {
                        break;
                    }
                }
            } else if self.accept("default") || self.accept("_") {
                a.def = true;
            } else {
                // 💡 match 形式: 値 => { ... }（カンマ区切り複数値も可）
                loop {
                    if self.accept("_") {
                        a.def = true;
                        break;
                    }
                    let v = self.expr()?;
                    a.vals.push(v);
                    if self.peek().text == "=>" {
                        break;
                    }
                    if !self.accept(",") {
                        break;
                    }
                }
            }
            self.accept(":");
            self.accept("=>");
            if self.peek().text == "{" {
                a.body = self.block()?;
            } else {
                // 💡 ブロックなしは次の case/default/} まで文を並べる
                while self.peek().text != "}"
                    && self.peek().text != "case"
                    && self.peek().text != "when"
                    && self.peek().text != "default"
                    && self.peek().kind != "eof"
                {
                    // 💡 match 形式の次 arm（値 => / _ =>）で止まる
                    if !a.body.is_empty() {
                        let mut j = self.pos;
                        while j < self.toks.len()
                            && self.toks[j].text != "=>"
                            && self.toks[j].text != "{"
                            && self.toks[j].text != "}"
                            && self.toks[j].kind != "eof"
                        {
                            j += 1;
                        }
                        if j < self.toks.len() && self.toks[j].text == "=>" && j - self.pos <= 5 {
                            break;
                        }
                    }
                    if self.accept(";") {
                        continue;
                    }
                    let st = self.stmt()?;
                    a.body.push(st);
                }
            }
            // 💡 arm 内の break は switch ではなく外側ループを抜ける
            arms.push(a);
        }
        let mut chain: Vec<Node> = Vec::new();
        let mut seen_default = false;
        for a in arms.iter() {
            if a.def {
                if seen_default {
                    return Err("switch の default が重複しています".to_string());
                }
                seen_default = true;
                chain = a.body.clone();
            }
        }
        for a in arms.into_iter().rev() {
            if a.def {
                continue;
            }
            let mut cond: Option<Node> = None;
            for v in a.vals {
                let eq = Node::Binary {
                    op: "==".to_string(),
                    l: Box::new(Node::Ident(tmp.clone())),
                    r: Box::new(v),
                };
                cond = Some(match cond {
                    None => eq,
                    Some(c) => Node::Binary {
                        op: "||".to_string(),
                        l: Box::new(c),
                        r: Box::new(eq),
                    },
                });
            }
            chain = vec![Node::If {
                cond: Box::new(cond.unwrap_or(Node::Bool(false))),
                then: a.body,
                else_: chain,
            }];
        }
        // 💡 一時変数への代入と if 連鎖を 1 文にまとめるため If(true) で包む
        let mut stmts = vec![Node::Let {
            name: tmp,
            val: Box::new(subject),
            type_: String::new(),
            global: false,
        }];
        stmts.extend(chain);
        Ok(Node::If {
            cond: Box::new(Node::Bool(true)),
            then: stmts,
            else_: Vec::new(),
        })
    }

    // 💡 lambda_expr は lambda(x) 式 / fn(x) => 式 / lambda(x) { ... } /
    // fn fact(n) { ... }（自己参照名付き）/ async lambda(x) 式 を読む。
    fn lambda_expr(&mut self, async_: bool) -> Result<Node, String> {
        let kw = self.next(); // 💡 lambda または fn
        let mut name = String::new();
        if kw.text == "fn" && self.peek().kind == "ident" {
            name = self.next().text;
        }
        self.expect("(")?;
        let mut params: Vec<String> = Vec::new();
        let mut param_types: Vec<String> = Vec::new();
        if !self.accept(")") {
            loop {
                let pt = self.next();
                if pt.kind != "ident" {
                    return Err(format!("{}行目: 引数名が必要です", pt.line));
                }
                params.push(pt.text);
                let typ = self.opt_type_annot()?;
                param_types.push(typ);
                if self.accept(")") {
                    break;
                }
                self.expect(",")?;
            }
        }
        let return_type = self.opt_type_annot()?;
        self.accept("=>");
        let body: Vec<Node> = if self.peek().text == "{" {
            self.block()?
        } else {
            let v = self.expr()?;
            vec![Node::Return {
                val: Some(Box::new(v)),
            }]
        };
        Ok(Node::Lambda {
            name,
            params,
            param_types,
            return_type,
            body,
            async_,
        })
    }
}

// 💡 FnModifiers は fn / static let の前置修飾子
#[derive(Default)]
struct FnModifiers {
    async_: bool,
    static_: bool,
    visibility: String,
}
