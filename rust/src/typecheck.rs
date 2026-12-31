// 📌 型検査と型推論（ジェネリクス・可視性・静的メンバーの静的検査）
use crate::ast::{ClassDecl, FnDecl, InstanceField, Node, Program, StaticField};
use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::rc::Rc;

// 💡 check_program は parse 後・run/convert 前に呼ぶ検査入口
// 💡 ジェネリクスの型引数と実引数の一致、型パラメータ束縛の整合、private/static のアクセス規則、多重継承の親解決、型注釈との一致を検査する
// 💡 型が推定できない箇所（unknown）は通す緩い検査で、動的な書き方を壊さない
pub fn check_program(prog: &Program) -> Result<(), String> {
    let mut c = Checker::new(prog);
    c.check(prog)
}

// 💡 infer_types は変数名→推定型を返す（生成側の自然な型付け用）
// 💡 キーはトップレベル変数がそのままの名前、静的フィールドが "Class.field"、関数・メソッドの引数とローカルが "fn.param" / "Class.method.local" 形式
// 💡 推定できないものは含めない。検査エラーがあっても推定できた分を返す
pub fn infer_types(prog: &Program) -> HashMap<String, String> {
    let mut c = Checker::new(prog);
    let _ = c.check(prog);
    let mut out = HashMap::with_capacity(c.inferred.len());
    for (k, v) in c.inferred {
        if !v.is_empty() && v != "unknown" {
            out.insert(k, v);
        }
    }
    out
}

// 💡 infer_return_types は関数・メソッド名→推定戻り値型を返す。
// キーは "fn" / "Class.method"。注釈があれば注釈、無ければ
// 引数の推定型（呼び出し側から集めた分を含む）で本体を再推定する。
pub fn infer_return_types(prog: &Program) -> HashMap<String, String> {
    let mut c = Checker::new(prog);
    let _ = c.check(prog);
    let mut out: HashMap<String, String> = HashMap::new();
    for s in &prog.stmts {
        match s {
            Node::Fn(f) => {
                if !f.return_type.is_empty() {
                    out.insert(f.name.clone(), normalize_type(&f.return_type));
                } else {
                    let t = c.infer_return_with(f, &f.name, None);
                    if !t.is_empty() && t != "unknown" {
                        out.insert(f.name.clone(), t);
                    }
                }
            }
            Node::Class(cls) => {
                for m in &cls.methods {
                    let key = format!("{}.{}", cls.name, m.name);
                    if !m.return_type.is_empty() {
                        out.insert(key, normalize_type(&m.return_type));
                    } else {
                        let t = c.infer_return_with(m, &key, Some(cls));
                        if !t.is_empty() && t != "unknown" {
                            out.insert(key, t);
                        }
                    }
                }
            }
            _ => {}
        }
    }
    out
}

// 💡 infer_field_types は "Class.field"→推定フィールド型を返す
pub fn infer_field_types(prog: &Program) -> HashMap<String, String> {
    let mut c = Checker::new(prog);
    let _ = c.check(prog);
    let mut out: HashMap<String, String> = HashMap::new();
    for s in &prog.stmts {
        let cls = match s {
            Node::Class(cls) => cls,
            _ => continue,
        };
        for x in c.chain(cls) {
            c.collect_field_types(&x);
            if let Some(fields) = c.field_types.get(&x.name).cloned() {
                for (name, t) in fields {
                    if !t.is_empty() && t != "unknown" {
                        out.entry(format!("{}.{}", cls.name, name)).or_insert(t);
                    }
                }
            }
        }
        // 💡 this.field = 引数 の引数推定型（呼び出し側由来）も拾う
        for m in &cls.methods {
            fn walk(
                c: &Checker,
                stmts: &[Node],
                cls: &Rc<ClassDecl>,
                m: &Rc<FnDecl>,
                out: &mut HashMap<String, String>,
            ) {
                for st in stmts {
                    match st {
                        Node::Assign { target, val } => {
                            if let Node::Member { obj, name } = target.as_ref() {
                                if let Node::Ident(id) = obj.as_ref() {
                                    if id == "this" {
                                        let key = format!("{}.{}", cls.name, name);
                                        if !out.contains_key(&key) {
                                            let t = c.simple_type_inferred(val, cls, m);
                                            if !t.is_empty() && t != "unknown" {
                                                out.insert(key, t);
                                            }
                                        }
                                    }
                                }
                            }
                        }
                        Node::If { then, else_, .. } => {
                            walk(c, then, cls, m, out);
                            walk(c, else_, cls, m, out);
                        }
                        Node::While { body, .. } => walk(c, body, cls, m, out),
                        Node::For { body, .. } => walk(c, body, cls, m, out),
                        Node::Try {
                            body,
                            catch,
                            finally,
                            ..
                        } => {
                            walk(c, body, cls, m, out);
                            walk(c, catch, cls, m, out);
                            walk(c, finally, cls, m, out);
                        }
                        _ => {}
                    }
                }
            }
            walk(&c, &m.body, cls, m, &mut out);
        }
    }
    out
}

// 💡 is_builtin_type は組み込み型名（正規化後）かどうかを返す
fn is_builtin_type(t: &str) -> bool {
    matches!(
        t,
        "int" | "float" | "string" | "bool" | "null" | "list" | "dict" | "any" | "unknown" | "void"
    )
}

// 💡 builtin_types は組み込み型名（正規化後）かどうかを返す
pub(crate) fn builtin_types(t: &str) -> bool {
    is_builtin_type(t)
}

// 💡 normalize_type は型名の表記ゆれ（str/List/number 等）を正規化する
pub(crate) fn normalize_type(t: &str) -> String {
    let t = t.trim();
    if t.is_empty() {
        return String::new();
    }
    if let Some(i) = t.find('<') {
        if t.ends_with('>') {
            let base = normalize_type(&t[..i]);
            let args: Vec<String> = split_type_args(&t[i + 1..t.len() - 1])
                .iter()
                .map(|a| normalize_type(a))
                .collect();
            return format!("{}<{}>", base, args.join(","));
        }
    }
    let lower = t.to_lowercase();
    match lower.as_str() {
        "str" => return "string".to_string(),
        "boolean" => return "bool".to_string(),
        "number" | "double" => return "float".to_string(),
        "integer" | "long" => return "int".to_string(),
        "array" => return "list".to_string(),
        "map" | "object" => return "dict".to_string(),
        _ => {}
    }
    if is_builtin_type(&lower) {
        return lower;
    }
    t.to_string()
}

// 💡 split_type_args は list<dict<string,int>> の内側を最上位カンマで割る
fn split_type_args(s: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut depth: i32 = 0;
    let mut start = 0usize;
    for (i, r) in s.char_indices() {
        match r {
            '<' => depth += 1,
            '>' => depth -= 1,
            ',' => {
                if depth == 0 {
                    out.push(s[start..i].trim().to_string());
                    start = i + 1;
                }
            }
            _ => {}
        }
    }
    if !s[start..].trim().is_empty() {
        out.push(s[start..].trim().to_string());
    }
    out
}

// 💡 type_base_args は型を基底名と型引数に分ける（Box<int> → Box, [int]）
pub(crate) fn type_base_args(t: &str) -> (String, Vec<String>) {
    let t = normalize_type(t);
    if let Some(i) = t.find('<') {
        if t.ends_with('>') {
            let args = split_type_args(&t[i + 1..t.len() - 1]);
            return (t[..i].to_string(), args);
        }
    }
    (t, Vec::new())
}

// 💡 type_param_set は型パラメータ名の集合を作る
pub(crate) fn type_param_set(params: &[String]) -> HashSet<String> {
    params.iter().cloned().collect()
}

// 💡 subst_type は型中の型パラメータを束縛で置き換える
pub(crate) fn subst_type(t: &str, bindings: &HashMap<String, String>) -> String {
    let t = normalize_type(t);
    if let Some(bound) = bindings.get(&t) {
        return bound.clone();
    }
    let (base, args) = type_base_args(&t);
    if args.is_empty() {
        return t;
    }
    let args: Vec<String> = args.iter().map(|a| subst_type(a, bindings)).collect();
    format!("{}<{}>", base, args.join(","))
}

// 💡 num_type は数値リテラルが整数値なら int、そうでなければ float を返す
pub(crate) fn num_type(v: f64) -> String {
    if v == (v as i64) as f64 {
        "int".to_string()
    } else {
        "float".to_string()
    }
}

// 💡 unify_elem はリスト・辞書の要素型や戻り値型の単純な統合
pub(crate) fn unify_elem(a: &str, b: &str) -> String {
    if a.is_empty() {
        return b.to_string();
    }
    if a == b {
        return a.to_string();
    }
    if (a == "int" && b == "float") || (a == "float" && b == "int") {
        return "float".to_string();
    }
    "unknown".to_string()
}

// 💡 is_numeric は数値型かどうかを返す
pub(crate) fn is_numeric(t: &str) -> bool {
    t == "int" || t == "float"
}

// 💡 check_arg_count は引数の個数が一致するか検査する
fn check_arg_count(what: &str, want: usize, got: usize) -> Result<(), String> {
    if want != got {
        return Err(format!(
            "{} の引数が {} 件ですが、{} 件渡されています",
            what, want, got
        ));
    }
    Ok(())
}

// 💡 class_type_name は型パラメータ付きのクラス型名を返す
fn class_type_name(cls: &ClassDecl) -> String {
    if cls.type_params.is_empty() {
        return cls.name.clone();
    }
    format!("{}<{}>", cls.name, cls.type_params.join(","))
}

// 📌 スコープ（変数名→型、注釈付きかどうか、親スコープ）
struct Scope {
    vars: HashMap<String, String>,
    annotated: HashMap<String, bool>,
    parent: Option<ScopeRef>,
}

type ScopeRef = Rc<RefCell<Scope>>;

// 💡 new_scope は親スコープを指定して新しいスコープを作る
fn new_scope(parent: Option<ScopeRef>) -> ScopeRef {
    Rc::new(RefCell::new(Scope {
        vars: HashMap::new(),
        annotated: HashMap::new(),
        parent,
    }))
}

// 💡 scope_lookup は親スコープを辿って変数の型を探す
fn scope_lookup(sc: &ScopeRef, name: &str) -> Option<String> {
    let mut cur = Some(sc.clone());
    while let Some(s) = cur {
        let (found, parent) = {
            let borrowed = s.borrow();
            (borrowed.vars.get(name).cloned(), borrowed.parent.clone())
        };
        if let Some(t) = found {
            return Some(t);
        }
        cur = parent;
    }
    None
}

// 💡 scope_is_annotated は変数が型注釈付きで宣言されたか返す
fn scope_is_annotated(sc: &ScopeRef, name: &str) -> bool {
    let mut cur = Some(sc.clone());
    while let Some(s) = cur {
        let (found, parent) = {
            let borrowed = s.borrow();
            (
                borrowed
                    .vars
                    .contains_key(name)
                    .then(|| borrowed.annotated.get(name).copied().unwrap_or(false)),
                borrowed.parent.clone(),
            )
        };
        if let Some(a) = found {
            return a;
        }
        cur = parent;
    }
    false
}

// 💡 scope_set は現在のスコープへ変数の型を記録する
fn scope_set(sc: &ScopeRef, name: &str, typ: &str, annotated: bool) {
    let mut borrowed = sc.borrow_mut();
    borrowed.vars.insert(name.to_string(), typ.to_string());
    borrowed.annotated.insert(name.to_string(), annotated);
}

// 💡 scope_assign_existing は既存変数の型を更新する（注釈付きは型を維持）
fn scope_assign_existing(sc: &ScopeRef, name: &str, typ: &str) -> bool {
    let mut cur = Some(sc.clone());
    while let Some(s) = cur {
        let parent = {
            let mut borrowed = s.borrow_mut();
            if borrowed.vars.contains_key(name) {
                if !borrowed.annotated.get(name).copied().unwrap_or(false) {
                    borrowed.vars.insert(name.to_string(), typ.to_string());
                }
                return true;
            }
            borrowed.parent.clone()
        };
        cur = parent;
    }
    false
}

// 💡 CheckCtx は検査中の文脈（所属クラス・型パラメータ・戻り値型）
#[derive(Clone, Default)]
struct CheckCtx {
    caller_class: Option<Rc<ClassDecl>>,
    in_static: bool,
    // 💡 nested は関数・メソッド・ラムダ本体内か（入れ子 fn の判定用）
    nested: bool,
    type_params: HashSet<String>,
    return_type: String,
    fn_name: String,
    qual_prefix: String,
    // 💡 loop_depth は break/continue が属するループの深さ
    loop_depth: usize,
    // 💡 can_return は return が書ける文脈か
    can_return: bool,
    // 💡 await_allowed は await が書ける文脈か
    await_allowed: bool,
    // 💡 in_lambda はラムダ本体内か（super はラムダ内では使えない）
    in_lambda: bool,
}

// 📌 型検査器（クラス・関数表、推定結果、フィールド型、戻り値キャッシュ）
pub(crate) struct Checker {
    classes: HashMap<String, Rc<ClassDecl>>,
    fns: HashMap<String, Rc<FnDecl>>,
    inferred: HashMap<String, String>,
    // 💡 field_types はクラス名→フィールド名→推定型（this.x 代入から収集）
    field_types: HashMap<String, HashMap<String, String>>,
    // 💡 return_cache は関数名→推定戻り値型（再帰ガード付き）
    return_cache: HashMap<String, String>,
    return_busy: HashSet<String>,
    // 💡 inferred_conflict は呼び出し側推定が衝突した引数キー
    inferred_conflict: HashSet<String>,
}

impl Checker {
    // 💡 new はトップレベルのクラス・関数宣言を集めて検査器を作る
    pub(crate) fn new(prog: &Program) -> Self {
        let mut c = Checker {
            classes: HashMap::new(),
            fns: HashMap::new(),
            inferred: HashMap::new(),
            field_types: HashMap::new(),
            return_cache: HashMap::new(),
            return_busy: HashSet::new(),
            inferred_conflict: HashSet::new(),
        };
        for s in &prog.stmts {
            match s {
                Node::Class(cls) => {
                    if let Some(prev) = c.classes.get(&cls.name).cloned() {
                        let mut merged = (*prev).clone();
                        crate::lower::merge_class_into(&mut merged, cls);
                        c.classes.insert(cls.name.clone(), Rc::new(merged));
                    } else {
                        c.classes.insert(cls.name.clone(), cls.clone());
                    }
                }
                Node::Fn(f) => {
                    c.fns.insert(f.name.clone(), f.clone());
                }
                _ => {}
            }
        }
        c
    }

    // 💡 check は宣言検査のあとトップレベル文を順に検査する
    pub(crate) fn check(&mut self, prog: &Program) -> Result<(), String> {
        self.check_decls()?;
        let top = new_scope(None);
        self.walk_stmts(
            &prog.stmts,
            &top,
            &CheckCtx {
                await_allowed: true,
                ..CheckCtx::default()
            },
        )
    }

    // 💡 check_decls はクラス・関数の宣言自体の整合（重複・親・循環・型名）を検査する
    fn check_decls(&self) -> Result<(), String> {
        for cls in self.classes.values() {
            let mut seen: HashSet<&str> = HashSet::new();
            for m in &cls.methods {
                if !seen.insert(m.name.as_str()) {
                    return Err(format!(
                        "クラス {} のメンバー {} が重複しています",
                        cls.name, m.name
                    ));
                }
            }
            for f in &cls.static_fields {
                if !seen.insert(f.name.as_str()) {
                    return Err(format!(
                        "クラス {} のメンバー {} が重複しています",
                        cls.name, f.name
                    ));
                }
            }
            for f in &cls.fields {
                if !seen.insert(f.name.as_str()) {
                    return Err(format!(
                        "クラス {} のメンバー {} が重複しています",
                        cls.name, f.name
                    ));
                }
            }
            for (i, parent_name) in cls.parent_names().iter().enumerate() {
                let parent = match self.classes.get(parent_name) {
                    Some(p) => p,
                    None => {
                        return Err(format!(
                            "クラス {} の親クラス {} が未定義です",
                            cls.name, parent_name
                        ));
                    }
                };
                if i < cls.parent_type_args.len() && !cls.parent_type_args[i].is_empty() {
                    if cls.parent_type_args[i].len() != parent.type_params.len() {
                        return Err(format!(
                            "クラス {} の親 {} への型引数が {} 件ですが、型パラメータは {} 件です",
                            cls.name,
                            parent_name,
                            cls.parent_type_args[i].len(),
                            parent.type_params.len()
                        ));
                    }
                    for ta in &cls.parent_type_args[i] {
                        self.check_type_name(ta, &type_param_set(&cls.type_params))?;
                    }
                }
            }
            self.check_cycle(cls, &mut HashSet::new(), &[])?;
        }
        Ok(())
    }

    // 💡 check_cycle は継承の循環を検出する
    fn check_cycle(
        &self,
        cls: &Rc<ClassDecl>,
        visiting: &mut HashSet<String>,
        path: &[String],
    ) -> Result<(), String> {
        if visiting.contains(&cls.name) {
            let mut full: Vec<String> = path.to_vec();
            full.push(cls.name.clone());
            return Err(format!("継承が循環しています: {}", full.join(" -> ")));
        }
        visiting.insert(cls.name.clone());
        let mut next_path: Vec<String> = path.to_vec();
        next_path.push(cls.name.clone());
        let mut result = Ok(());
        for name in cls.parent_names() {
            if let Some(parent) = self.classes.get(&name) {
                if let Err(e) = self.check_cycle(parent, visiting, &next_path) {
                    result = Err(e);
                    break;
                }
            }
        }
        visiting.remove(&cls.name);
        result
    }

    // 💡 check_type_name は型名が組み込み・宣言済みクラス・型パラメータのいずれかか検査する
    fn check_type_name(&self, t: &str, type_params: &HashSet<String>) -> Result<(), String> {
        let (base, args) = type_base_args(t);
        if base.is_empty() {
            return Ok(());
        }
        if !is_builtin_type(&base) && !type_params.contains(&base) {
            if !self.classes.contains_key(&base) {
                return Err(format!("未定義の型です: {}", t));
            }
        }
        for a in &args {
            self.check_type_name(a, type_params)?;
        }
        Ok(())
    }

    // 💡 chain は多重継承の線形化（interp/lower と同じ順序）
    pub(crate) fn chain(&self, cls: &Rc<ClassDecl>) -> Vec<Rc<ClassDecl>> {
        let mut out = Vec::new();
        let mut seen: HashSet<String> = HashSet::new();
        self.chain_walk(cls, &mut seen, &mut out);
        out
    }

    // 💡 chain_walk は継承チェーンを深さ優先で辿る
    fn chain_walk(
        &self,
        cls: &Rc<ClassDecl>,
        seen: &mut HashSet<String>,
        out: &mut Vec<Rc<ClassDecl>>,
    ) {
        if !seen.insert(cls.name.clone()) {
            return;
        }
        out.push(cls.clone());
        for name in cls.parent_names() {
            if let Some(parent) = self.classes.get(&name) {
                self.chain_walk(parent, seen, out);
            }
        }
    }

    // 💡 find_method は継承チェーン上でメソッドを探し、定義クラスも返す
    pub(crate) fn find_method(&self, cls: &Rc<ClassDecl>, name: &str) -> Option<(Rc<FnDecl>, Rc<ClassDecl>)> {
        for x in self.chain(cls) {
            for m in &x.methods {
                if m.name == name {
                    return Some((m.clone(), x.clone()));
                }
            }
        }
        None
    }

    // 💡 find_instance_field は継承チェーン上でインスタンスフィールドを探し、定義クラスも返す
    fn find_instance_field(
        &self,
        cls: &Rc<ClassDecl>,
        name: &str,
    ) -> Option<(Rc<InstanceField>, Rc<ClassDecl>)> {
        for x in self.chain(cls) {
            for f in &x.fields {
                if f.name == name {
                    return Some((f.clone(), x.clone()));
                }
            }
        }
        None
    }

    // 💡 find_static_field は継承チェーン上で静的フィールドを探し、定義クラスも返す
    pub(crate) fn find_static_field(
        &self,
        cls: &Rc<ClassDecl>,
        name: &str,
    ) -> Option<(Rc<StaticField>, Rc<ClassDecl>)> {
        for x in self.chain(cls) {
            for f in &x.static_fields {
                if f.name == name {
                    return Some((f.clone(), x.clone()));
                }
            }
        }
        None
    }

    // 💡 compatible は want へ got を代入できるか（unknown/any は常に可、int→float は可）
    pub(crate) fn compatible(&self, want: &str, got: &str, type_params: &HashSet<String>) -> bool {
        let want = normalize_type(want);
        let got = normalize_type(got);
        if want.is_empty()
            || got.is_empty()
            || want == "unknown"
            || got == "unknown"
            || want == "any"
            || got == "any"
        {
            return true;
        }
        if type_params.contains(&want) || type_params.contains(&got) {
            return true;
        }
        if want == got {
            return true;
        }
        if want == "float" && got == "int" {
            return true;
        }
        let (wb, wa) = type_base_args(&want);
        let (gb, ga) = type_base_args(&got);
        if wb == gb {
            if wa.is_empty() || ga.is_empty() {
                return true;
            }
            if wa.len() != ga.len() {
                return false;
            }
            for i in 0..wa.len() {
                if !self.compatible(&wa[i], &ga[i], type_params) {
                    return false;
                }
            }
            return true;
        }
        // 💡 サブクラス→親クラスは可
        if let Some(got_cls) = self.classes.get(&gb) {
            for x in self.chain(got_cls) {
                if x.name == wb {
                    return true;
                }
            }
        }
        false
    }

    // 💡 unify_binding は型パラメータ束縛を1件追加し、既存束縛との不整合をエラーにする
    // 💡 param_type が T / list<T> 等のとき arg_type から T を推定する単純な単一化
    pub(crate) fn unify_binding(
        &self,
        param_type: &str,
        arg_type: &str,
        bindings: &mut HashMap<String, String>,
        type_params: &HashSet<String>,
    ) -> Result<(), String> {
        let param_type = normalize_type(param_type);
        let arg_type = normalize_type(arg_type);
        if param_type.is_empty()
            || arg_type.is_empty()
            || arg_type == "unknown"
            || arg_type == "any"
        {
            return Ok(());
        }
        if type_params.contains(&param_type) {
            if let Some(existing) = bindings.get(&param_type) {
                if !self.compatible(existing, &arg_type, type_params)
                    || !self.compatible(&arg_type, existing, type_params)
                {
                    return Err(format!(
                        "型パラメータ {} の束縛が一致しません: {} と {}",
                        param_type, existing, arg_type
                    ));
                }
                return Ok(());
            }
            bindings.insert(param_type, arg_type);
            return Ok(());
        }
        let (_, pa) = type_base_args(&param_type);
        let (_, aa) = type_base_args(&arg_type);
        if !pa.is_empty() && pa.len() == aa.len() {
            for i in 0..pa.len() {
                self.unify_binding(&pa[i], &aa[i], bindings, type_params)?;
            }
        }
        Ok(())
    }

    // 💡 check_call_args はジェネリクス呼び出しの型引数・実引数・束縛整合を検査する
    // 💡 型注釈がある場合は注釈へ代入して検査し、注釈が無い場合は単純規則として i 番目の引数を i 番目の型パラメータに対応付けて型引数と照合する
    fn check_call_args(
        &self,
        what: &str,
        type_params: &[String],
        type_args: &[String],
        param_types: &[String],
        arg_types: &[String],
        ctx: &CheckCtx,
    ) -> Result<HashMap<String, String>, String> {
        let mut bindings: HashMap<String, String> = HashMap::new();
        if !type_args.is_empty() {
            if type_args.len() != type_params.len() {
                return Err(format!(
                    "{} の型引数が {} 件ですが、型パラメータは {} 件です",
                    what,
                    type_args.len(),
                    type_params.len()
                ));
            }
            for (i, ta) in type_args.iter().enumerate() {
                self.check_type_name(ta, &ctx.type_params)?;
                bindings.insert(type_params[i].clone(), normalize_type(ta));
            }
        }
        let tp_set = type_param_set(type_params);
        let has_annot = param_types.iter().any(|pt| !pt.is_empty());
        for (i, arg_type) in arg_types.iter().enumerate() {
            if i < param_types.len() && !param_types[i].is_empty() {
                // 💡 型引数が無い場合は実引数から束縛を推定し、整合を検査する
                if type_args.is_empty() {
                    self.unify_binding(&param_types[i], arg_type, &mut bindings, &tp_set)
                        .map_err(|e| format!("{}: {}", what, e))?;
                }
                let want = subst_type(&param_types[i], &bindings);
                if !self.compatible(&want, arg_type, &ctx.type_params) {
                    return Err(format!(
                        "{} の第{}引数の型が一致しません: 期待 {}、実際 {}",
                        what,
                        i + 1,
                        want,
                        arg_type
                    ));
                }
                continue;
            }
            if !has_annot && !type_args.is_empty() && i < type_args.len() {
                if !self.compatible(&type_args[i], arg_type, &ctx.type_params) {
                    return Err(format!(
                        "{} の第{}引数の型が型引数と一致しません: 期待 {}、実際 {}",
                        what,
                        i + 1,
                        normalize_type(&type_args[i]),
                        arg_type
                    ));
                }
            }
        }
        Ok(bindings)
    }
}

// 📌 文の検査
impl Checker {
    // 💡 walk_stmts は文の列を順に検査する
    fn walk_stmts(&mut self, stmts: &[Node], sc: &ScopeRef, ctx: &CheckCtx) -> Result<(), String> {
        for s in stmts {
            self.walk_stmt(s, sc, ctx)?;
        }
        Ok(())
    }

    // 💡 walk_stmt は文1件を検査する
    fn walk_stmt(&mut self, s: &Node, sc: &ScopeRef, ctx: &CheckCtx) -> Result<(), String> {
        match s {
            Node::Let {
                name, val, type_, ..
            } => {
                self.check_type_name(type_, &ctx.type_params)?;
                let got = self.expr_type(val, sc, ctx)?;
                if !type_.is_empty() && !self.compatible(type_, &got, &ctx.type_params) {
                    return Err(format!(
                        "変数 {} の型注釈 {} と初期値の型 {} が一致しません",
                        name,
                        normalize_type(type_),
                        got
                    ));
                }
                let typ = if !type_.is_empty() {
                    normalize_type(type_)
                } else {
                    got
                };
                scope_set(sc, name, &typ, !type_.is_empty());
                self.record_inferred(ctx, name, &typ);
                Ok(())
            }
            Node::Assign { target, val } => {
                let got = self.expr_type(val, sc, ctx)?;
                match target.as_ref() {
                    Node::Ident(name) => {
                        if let Some(want) = scope_lookup(sc, name) {
                            if scope_is_annotated(sc, name)
                                && !self.compatible(&want, &got, &ctx.type_params)
                            {
                                return Err(format!(
                                    "変数 {}（{}）へ {} は代入できません",
                                    name, want, got
                                ));
                            }
                        }
                        if !scope_assign_existing(sc, name, &got) {
                            scope_set(sc, name, &got, false);
                        }
                        self.record_inferred(ctx, name, &got);
                        Ok(())
                    }
                    Node::Member { obj, name } => {
                        self.check_member_assign(obj, name, &got, sc, ctx)
                    }
                    Node::Index { .. } => {
                        self.expr_type(target, sc, ctx)?;
                        Ok(())
                    }
                    _ => Ok(()),
                }
            }
            Node::ExprStmt { val } => {
                self.expr_type(val, sc, ctx)?;
                Ok(())
            }
            Node::If { cond, then, else_ } => {
                self.expr_type(cond, sc, ctx)?;
                self.walk_stmts(then, sc, ctx)?;
                self.walk_stmts(else_, sc, ctx)
            }
            Node::While { cond, body } => {
                self.expr_type(cond, sc, ctx)?;
                let mut child = ctx.clone();
                child.loop_depth += 1;
                self.walk_stmts(body, sc, &child)
            }
            Node::For { var, iter, body } => {
                let iter_type = self.expr_type(iter, sc, ctx)?;
                let mut elem = "unknown".to_string();
                let (base, args) = type_base_args(&iter_type);
                if base == "list" {
                    if !args.is_empty() {
                        elem = args[0].clone();
                    }
                } else if iter_type != "unknown" && iter_type != "any" {
                    return Err(format!(
                        "for で回せるのはリストです（{} が指定されています）",
                        iter_type
                    ));
                }
                scope_set(sc, var, &elem, false);
                self.record_inferred(ctx, var, &elem);
                let mut child = ctx.clone();
                child.loop_depth += 1;
                self.walk_stmts(body, sc, &child)
            }
            Node::Fn(f) => self.check_fn(f, sc, ctx),
            Node::Class(cls) => self.check_class(cls, sc),
            Node::Return { val } => {
                if !ctx.can_return {
                    return Err(
                        "return は関数・メソッド・ラムダ内でのみ使えます".to_string()
                    );
                }
                let got = match val {
                    Some(v) => self.expr_type(v, sc, ctx)?,
                    None => "unknown".to_string(),
                };
                if !ctx.return_type.is_empty()
                    && !self.compatible(&ctx.return_type, &got, &ctx.type_params)
                {
                    return Err(format!(
                        "{} の戻り値型 {} と実際の {} が一致しません",
                        ctx.fn_name,
                        normalize_type(&ctx.return_type),
                        got
                    ));
                }
                Ok(())
            }
            Node::Throw(val) => {
                self.expr_type(val, sc, ctx)?;
                Ok(())
            }
            Node::Try {
                body,
                catch_var,
                catch,
                finally,
                ..
            } => {
                self.walk_stmts(body, sc, ctx)?;
                if !catch_var.is_empty() {
                    scope_set(sc, catch_var, "unknown", false);
                }
                self.walk_stmts(catch, sc, ctx)?;
                self.walk_stmts(finally, sc, ctx)
            }
            Node::Break => {
                if ctx.loop_depth == 0 {
                    return Err(
                        "break はループ内でのみ使えます（switch arm 内の break は外側ループを抜けます）"
                            .to_string(),
                    );
                }
                Ok(())
            }
            Node::Continue => {
                if ctx.loop_depth == 0 {
                    return Err("continue はループ内でのみ使えます".to_string());
                }
                Ok(())
            }
            _ => Ok(()),
        }
    }

    // 💡 record_inferred は推定型を修飾名キーで記録する（unknown は記録しない）
    fn record_inferred(&mut self, ctx: &CheckCtx, name: &str, typ: &str) {
        if typ.is_empty() || typ == "unknown" {
            return;
        }
        let key = if ctx.qual_prefix.is_empty() {
            name.to_string()
        } else {
            format!("{}.{}", ctx.qual_prefix, name)
        };
        self.inferred.insert(key, typ.to_string());
    }

    // 💡 record_param_inferred は呼び出し側の実引数型から未注釈引数の型を推定する。
    // 複数呼び出しで衝突したら推定を取り消す（汎用値型へ戻す）。
    fn record_param_inferred(&mut self, key: &str, typ: &str) {
        let typ = normalize_type(typ);
        if typ.is_empty() || typ == "unknown" || typ == "any" || self.inferred_conflict.contains(key) {
            return;
        }
        if let Some(existing) = self.inferred.get(key).cloned() {
            let merged = crate::runtimecheck::unify_type(&existing, &typ);
            if merged == "unknown" {
                self.inferred.remove(key);
                self.inferred_conflict.insert(key.to_string());
                return;
            }
            self.inferred.insert(key.to_string(), merged);
            return;
        }
        self.inferred.insert(key.to_string(), typ);
    }

    // 💡 simple_type_inferred は引数推定型を根拠に単純式の型を返す
    fn simple_type_inferred(&self, n: &Node, cls: &Rc<ClassDecl>, m: &Rc<FnDecl>) -> String {
        let mut vars: HashMap<String, String> = HashMap::new();
        for (i, p) in m.params.iter().enumerate() {
            if i < m.param_types.len() && !m.param_types[i].is_empty() {
                vars.insert(p.clone(), normalize_type(&m.param_types[i]));
            } else if let Some(t) = self
                .inferred
                .get(&format!("{}.{}.{}", cls.name, m.name, p))
            {
                vars.insert(p.clone(), t.clone());
            }
        }
        let t = crate::runtimecheck::annotated_expr_type(n, &vars);
        if !t.is_empty() {
            return t;
        }
        self.simple_type(n, &vars)
    }

    // 💡 check_fn は関数本体を検査する（クラス外文脈）
    fn check_fn(
        &mut self,
        f: &Rc<FnDecl>,
        outer: &ScopeRef,
        outer_ctx: &CheckCtx,
    ) -> Result<(), String> {
        let mut tp = type_param_set(&f.type_params);
        if outer_ctx.nested {
            for name in &outer_ctx.type_params {
                tp.insert(name.clone());
            }
        }
        for pt in &f.param_types {
            self.check_type_name(pt, &tp)?;
        }
        self.check_type_name(&f.return_type, &tp)?;
        let sc = new_scope(Some(outer.clone()));
        let mut ctx = CheckCtx {
            type_params: tp,
            return_type: f.return_type.clone(),
            fn_name: f.name.clone(),
            qual_prefix: f.name.clone(),
            can_return: true,
            await_allowed: f.async_,
            nested: true,
            ..CheckCtx::default()
        };
        if outer_ctx.nested {
            // 💡 入れ子関数はラムダとして扱う（this はキャプチャ可、super は不可）
            ctx.caller_class = outer_ctx.caller_class.clone();
            ctx.in_static = outer_ctx.in_static;
            ctx.in_lambda = true;
            ctx.qual_prefix = String::new();
        }
        for (i, p) in f.params.iter().enumerate() {
            let typ = if i < f.param_types.len() && !f.param_types[i].is_empty() {
                normalize_type(&f.param_types[i])
            } else {
                "unknown".to_string()
            };
            scope_set(&sc, p, &typ, typ != "unknown");
            self.record_inferred(&ctx, p, &typ);
        }
        self.walk_stmts(&f.body, &sc, &ctx)
    }

    // 💡 check_class は静的フィールド初期化子と全メソッド本体を検査する
    fn check_class(&mut self, cls: &Rc<ClassDecl>, outer: &ScopeRef) -> Result<(), String> {
        let tp = type_param_set(&cls.type_params);
        for f in &cls.static_fields {
            self.check_type_name(&f.type_, &tp)?;
            let ctx = CheckCtx {
                caller_class: Some(cls.clone()),
                in_static: true,
                type_params: tp.clone(),
                qual_prefix: cls.name.clone(),
                ..CheckCtx::default()
            };
            let got = match &f.val {
                Some(v) => self.expr_type(v, outer, &ctx)?,
                None => "unknown".to_string(),
            };
            if !f.type_.is_empty() && !self.compatible(&f.type_, &got, &tp) {
                return Err(format!(
                    "静的フィールド {}.{} の型注釈 {} と初期値の型 {} が一致しません",
                    cls.name,
                    f.name,
                    normalize_type(&f.type_),
                    got
                ));
            }
            let typ = if !f.type_.is_empty() {
                normalize_type(&f.type_)
            } else {
                got
            };
            self.inferred
                .insert(format!("{}.{}", cls.name, f.name), typ);
        }
        for f in &cls.fields {
            self.check_type_name(&f.type_, &tp)?;
            // 💡 初期化子はインスタンス文脈（this 可、定義クラスの private 可）
            let ctx = CheckCtx {
                caller_class: Some(cls.clone()),
                in_static: false,
                type_params: tp.clone(),
                qual_prefix: cls.name.clone(),
                ..CheckCtx::default()
            };
            let got = match &f.val {
                Some(v) => self.expr_type(v, outer, &ctx)?,
                None => "null".to_string(),
            };
            if !f.type_.is_empty() && f.val.is_some() && !self.compatible(&f.type_, &got, &tp) {
                return Err(format!(
                    "フィールド {}.{} の型注釈 {} と初期値の型 {} が一致しません",
                    cls.name,
                    f.name,
                    normalize_type(&f.type_),
                    got
                ));
            }
            let typ = if !f.type_.is_empty() {
                normalize_type(&f.type_)
            } else {
                got
            };
            self.inferred
                .insert(format!("{}.{}", cls.name, f.name), typ);
        }
        for m in &cls.methods {
            let mut mtp = type_param_set(&cls.type_params);
            for p in &m.type_params {
                mtp.insert(p.clone());
            }
            for pt in &m.param_types {
                self.check_type_name(pt, &mtp)?;
            }
            self.check_type_name(&m.return_type, &mtp)?;
            let sc = new_scope(Some(outer.clone()));
            let ctx = CheckCtx {
                caller_class: Some(cls.clone()),
                in_static: m.static_,
                type_params: mtp,
                return_type: m.return_type.clone(),
                fn_name: format!("{}.{}", cls.name, m.name),
                qual_prefix: format!("{}.{}", cls.name, m.name),
                can_return: true,
                await_allowed: m.async_,
                nested: true,
                ..CheckCtx::default()
            };
            for (i, p) in m.params.iter().enumerate() {
                let typ = if i < m.param_types.len() && !m.param_types[i].is_empty() {
                    normalize_type(&m.param_types[i])
                } else {
                    "unknown".to_string()
                };
                scope_set(&sc, p, &typ, typ != "unknown");
                self.record_inferred(&ctx, p, &typ);
            }
            self.walk_stmts(&m.body, &sc, &ctx)?;
        }
        self.collect_field_types(cls);
        Ok(())
    }

    // 💡 collect_field_types は this.x 代入からインスタンスフィールド型を集める
    fn collect_field_types(&mut self, cls: &Rc<ClassDecl>) {
        if self.field_types.contains_key(&cls.name) {
            return;
        }
        let mut fields: HashMap<String, String> = HashMap::new();
        for f in &cls.fields {
            if !f.type_.is_empty() {
                fields.insert(f.name.clone(), normalize_type(&f.type_));
            } else if let Some(v) = &f.val {
                let t = self.simple_type(v, &HashMap::new());
                fields.insert(f.name.clone(), t);
            }
        }
        for m in &cls.methods {
            if m.static_ {
                continue;
            }
            let mut params: HashMap<String, String> = HashMap::new();
            for (i, p) in m.params.iter().enumerate() {
                if i < m.param_types.len() && !m.param_types[i].is_empty() {
                    params.insert(p.clone(), normalize_type(&m.param_types[i]));
                }
            }
            self.collect_fields_from(&m.body, &params, &mut fields);
        }
        self.field_types.insert(cls.name.clone(), fields);
    }

    // 💡 collect_fields_from は文を再帰的に辿って this.x 代入を集める
    fn collect_fields_from(
        &self,
        stmts: &[Node],
        params: &HashMap<String, String>,
        fields: &mut HashMap<String, String>,
    ) {
        for s in stmts {
            match s {
                Node::Assign { target, val } => {
                    if let Node::Member { obj, name } = target.as_ref() {
                        if let Node::Ident(id) = obj.as_ref() {
                            if id == "this" && !fields.contains_key(name) {
                                let t = self.simple_type(val, params);
                                fields.insert(name.clone(), t);
                            }
                        }
                    }
                }
                Node::If { then, else_, .. } => {
                    self.collect_fields_from(then, params, fields);
                    self.collect_fields_from(else_, params, fields);
                }
                Node::While { body, .. } => self.collect_fields_from(body, params, fields),
                Node::For { body, .. } => self.collect_fields_from(body, params, fields),
                Node::Try {
                    body,
                    catch,
                    finally,
                    ..
                } => {
                    self.collect_fields_from(body, params, fields);
                    self.collect_fields_from(catch, params, fields);
                    self.collect_fields_from(finally, params, fields);
                }
                _ => {}
            }
        }
    }

    // 💡 simple_type は副作用のない単純な型推定（フィールド型収集用）
    fn simple_type(&self, n: &Node, vars: &HashMap<String, String>) -> String {
        match n {
            Node::Num(v) => num_type(*v),
            Node::Str(_) => "string".to_string(),
            Node::Bool(_) => "bool".to_string(),
            Node::Null => "null".to_string(),
            Node::List(elems) => {
                let mut elem = String::new();
                for e in elems {
                    elem = crate::runtimecheck::unify_type(&elem, &self.simple_type(e, vars));
                }
                if !elem.is_empty() && elem != "unknown" && elem != "null" {
                    format!("list<{}>", elem)
                } else {
                    "list".to_string()
                }
            }
            Node::Dict { vals, .. } => {
                let mut elem = String::new();
                for v in vals {
                    elem = crate::runtimecheck::unify_type(&elem, &self.simple_type(v, vars));
                }
                if !elem.is_empty() && elem != "unknown" && elem != "null" {
                    format!("dict<string,{}>", elem)
                } else {
                    "dict".to_string()
                }
            }
            Node::Ident(name) => vars
                .get(name)
                .cloned()
                .unwrap_or_else(|| "unknown".to_string()),
            Node::Call { name, type_args, .. } => {
                if self.classes.contains_key(name) {
                    if !type_args.is_empty() {
                        format!("{}<{}>", name, type_args.join(","))
                    } else {
                        name.clone()
                    }
                } else {
                    match name.as_str() {
                        "len" | "int" => "int".to_string(),
                        "str" => "string".to_string(),
                        "range" => "list<int>".to_string(),
                        _ => "unknown".to_string(),
                    }
                }
            }
            Node::Binary { op, l, r } => {
                let lt = self.simple_type(l, vars);
                let rt = self.simple_type(r, vars);
                match op.as_str() {
                    "&&" | "||" | "==" | "!=" | "<" | "<=" | ">" | ">=" => "bool".to_string(),
                    "+" => {
                        if lt == "string" || rt == "string" {
                            "string".to_string()
                        } else if is_numeric(&lt) && is_numeric(&rt) {
                            unify_elem(&lt, &rt)
                        } else {
                            "unknown".to_string()
                        }
                    }
                    "-" | "*" | "%" => {
                        if is_numeric(&lt) && is_numeric(&rt) {
                            unify_elem(&lt, &rt)
                        } else {
                            "unknown".to_string()
                        }
                    }
                    "/" => {
                        if is_numeric(&lt) && is_numeric(&rt) {
                            "float".to_string()
                        } else {
                            "unknown".to_string()
                        }
                    }
                    _ => "unknown".to_string(),
                }
            }
            Node::Unary { op, v } => {
                if op == "!" {
                    "bool".to_string()
                } else {
                    self.simple_type(v, vars)
                }
            }
            Node::Index { obj, .. } => {
                let (base, args) = type_base_args(&self.simple_type(obj, vars));
                if base == "list" && !args.is_empty() {
                    args[0].clone()
                } else if base == "dict" && args.len() > 1 {
                    args[1].clone()
                } else if base == "string" {
                    "string".to_string()
                } else {
                    "unknown".to_string()
                }
            }
            _ => "unknown".to_string(),
        }
    }

    // 💡 check_member_assign はメンバー代入（静的フィールド・this.field）の規則を検査する
    fn check_member_assign(
        &mut self,
        obj: &Node,
        name: &str,
        got: &str,
        sc: &ScopeRef,
        ctx: &CheckCtx,
    ) -> Result<(), String> {
        if let Some(cls) = self.class_ref(obj, sc) {
            match self.find_static_field(&cls, name) {
                None => {
                    if let Some((_, f_def)) = self.find_instance_field(&cls, name) {
                        return Err(format!(
                            "インスタンスフィールド {}.{} へはインスタンス経由でアクセスしてください",
                            f_def.name, name
                        ));
                    }
                    if self.find_method(&cls, name).is_some() {
                        return Err(format!("メソッド {}.{} へは代入できません", cls.name, name));
                    }
                    return Err(format!(
                        "未定義の静的フィールド: {}.{}（static let で宣言してください）",
                        cls.name, name
                    ));
                }
                Some((f, defining)) => {
                    self.check_private_access(&defining, &f.visibility, name, ctx)?;
                    if !f.type_.is_empty() && !self.compatible(&f.type_, got, &ctx.type_params) {
                        return Err(format!(
                            "静的フィールド {}.{}（{}）へ {} は代入できません",
                            defining.name,
                            name,
                            normalize_type(&f.type_),
                            got
                        ));
                    }
                    return Ok(());
                }
            }
        }
        if let Node::Ident(id) = obj {
            if id == "this" {
                if ctx.caller_class.is_none() || ctx.in_static {
                    return Err("this はインスタンスメソッド内でのみ使えます".to_string());
                }
                let caller = ctx.caller_class.as_ref().unwrap().clone();
                return self.check_instance_field_assign(&caller, name, got, ctx);
            }
        }
        let obj_type = self.expr_type(obj, sc, ctx)?;
        let (base, _) = type_base_args(&obj_type);
        if let Some(cls) = self.classes.get(&base).cloned() {
            return self.check_instance_field_assign(&cls, name, got, ctx);
        }
        Ok(())
    }

    // 💡 check_instance_field_assign はインスタンス経由のフィールド代入規則を検査する
    fn check_instance_field_assign(
        &self,
        cls: &Rc<ClassDecl>,
        name: &str,
        got: &str,
        ctx: &CheckCtx,
    ) -> Result<(), String> {
        if let Some((f, defining)) = self.find_instance_field(cls, name) {
            self.check_private_access(&defining, &f.visibility, name, ctx)?;
            if !f.type_.is_empty() && !self.compatible(&f.type_, got, &ctx.type_params) {
                return Err(format!(
                    "フィールド {}.{}（{}）へ {} は代入できません",
                    defining.name,
                    name,
                    normalize_type(&f.type_),
                    got
                ));
            }
            return Ok(());
        }
        if let Some((_, defining)) = self.find_static_field(cls, name) {
            return Err(format!(
                "静的フィールド {}.{} へは {}.{} = ... と代入してください",
                defining.name, name, defining.name, name
            ));
        }
        Ok(())
    }

    // 💡 class_ref は式が変数で上書きされていないクラス名ならそのクラスを返す
    fn class_ref(&self, n: &Node, sc: &ScopeRef) -> Option<Rc<ClassDecl>> {
        if let Node::Ident(name) = n {
            if name == "this" || name == "super" {
                return None;
            }
            if scope_lookup(sc, name).is_some() {
                return None;
            }
            return self.classes.get(name).cloned();
        }
        None
    }

    // 💡 check_private_access は private メンバーへのクラス外アクセスを弾く
    fn check_private_access(
        &self,
        defining: &Rc<ClassDecl>,
        visibility: &str,
        name: &str,
        ctx: &CheckCtx,
    ) -> Result<(), String> {
        if visibility != "private" {
            return Ok(());
        }
        if let Some(caller) = &ctx.caller_class {
            if caller.name == defining.name {
                return Ok(());
            }
        }
        Err(format!(
            "private メンバー {}.{} へはクラス外からアクセスできません",
            defining.name, name
        ))
    }

    // 💡 receiver_class はレシーバ式のクラスを推定する（不明なら None）
    fn receiver_class(
        &mut self,
        n: &Node,
        sc: &ScopeRef,
        ctx: &CheckCtx,
    ) -> Result<(Option<Rc<ClassDecl>>, String), String> {
        if let Node::Ident(name) = n {
            match name.as_str() {
                "this" => {
                    if ctx.caller_class.is_none() || ctx.in_static {
                        return Err("this はインスタンスメソッド内でのみ使えます".to_string());
                    }
                    let caller = ctx.caller_class.as_ref().unwrap().clone();
                    let typ = caller.name.clone();
                    return Ok((Some(caller), typ));
                }
                "super" => {
                    let caller = match &ctx.caller_class {
                        Some(c) => c.clone(),
                        None => {
                            return Err("super はメソッド内でのみ使えます".to_string());
                        }
                    };
                    let names = caller.parent_names();
                    if names.is_empty() {
                        return Err(format!("クラス {} には親クラスがありません", caller.name));
                    }
                    let parent = self.classes.get(&names[0]).cloned();
                    return Ok((parent, names[0].clone()));
                }
                _ => {}
            }
        }
        let typ = self.expr_type(n, sc, ctx)?;
        let (base, _) = type_base_args(&typ);
        if let Some(cls) = self.classes.get(&base) {
            return Ok((Some(cls.clone()), typ));
        }
        Ok((None, typ))
    }

    // 💡 arg_types は実引数の推定型を順に集める
    fn arg_types(
        &mut self,
        args: &[Node],
        sc: &ScopeRef,
        ctx: &CheckCtx,
    ) -> Result<Vec<String>, String> {
        let mut out = Vec::with_capacity(args.len());
        for a in args {
            out.push(self.expr_type(a, sc, ctx)?);
        }
        Ok(out)
    }
}

// 📌 式の検査と型推定
impl Checker {
    // 💡 expr_type は式を検査しながら推定型を返す
    fn expr_type(&mut self, n: &Node, sc: &ScopeRef, ctx: &CheckCtx) -> Result<String, String> {
        match n {
            Node::Num(v) => Ok(num_type(*v)),
            Node::Str(_) => Ok("string".to_string()),
            Node::Bool(_) => Ok("bool".to_string()),
            Node::Null => Ok("null".to_string()),
            Node::Ident(name) => match name.as_str() {
                "this" => {
                    if ctx.caller_class.is_none() || ctx.in_static {
                        return Err("this はインスタンスメソッド内でのみ使えます".to_string());
                    }
                    Ok(class_type_name(ctx.caller_class.as_ref().unwrap()))
                }
                "super" => {
                    if ctx.in_lambda {
                        Err("super はラムダ内では使えません".to_string())
                    } else {
                        Err("super はメソッド呼び出しでのみ使えます".to_string())
                    }
                }
                _ => match scope_lookup(sc, name) {
                    Some(t) => Ok(t),
                    None => match name.as_str() {
                        "print" | "len" | "range" | "str" | "int" | "push" => Err(format!(
                            "組み込み関数 {} は値として使えません（lambda で包んでください）",
                            name
                        )),
                        _ => Ok("unknown".to_string()),
                    },
                },
            },
            Node::List(elems) => {
                let mut elem = String::new();
                for e in elems {
                    let t = self.expr_type(e, sc, ctx)?;
                    elem = unify_elem(&elem, &t);
                }
                if elem.is_empty() || elem == "unknown" || elem == "null" {
                    Ok("list".to_string())
                } else {
                    Ok(format!("list<{}>", elem))
                }
            }
            Node::Dict { vals, .. } => {
                let mut elem = String::new();
                for v in vals {
                    let t = self.expr_type(v, sc, ctx)?;
                    elem = unify_elem(&elem, &t);
                }
                if elem.is_empty() || elem == "unknown" || elem == "null" {
                    Ok("dict".to_string())
                } else {
                    Ok(format!("dict<string,{}>", elem))
                }
            }
            Node::Index { obj, idx } => {
                let obj_type = self.expr_type(obj, sc, ctx)?;
                self.expr_type(idx, sc, ctx)?;
                let (base, args) = type_base_args(&obj_type);
                match base.as_str() {
                    "list" => {
                        if !args.is_empty() {
                            return Ok(args[0].clone());
                        }
                    }
                    "string" => return Ok("string".to_string()),
                    "dict" => {
                        if args.len() > 1 {
                            return Ok(args[1].clone());
                        }
                    }
                    _ => {}
                }
                Ok("unknown".to_string())
            }
            Node::Unary { op, v } => {
                let t = self.expr_type(v, sc, ctx)?;
                if op == "!" {
                    return Ok("bool".to_string());
                }
                if t == "int" || t == "float" {
                    return Ok(t);
                }
                Ok("unknown".to_string())
            }
            Node::Binary { op, l, r } => self.binary_type(op, l, r, sc, ctx),
            Node::Await(v) => {
                if !ctx.await_allowed {
                    return Err(
                        "await は async 関数・async ラムダ内（またはトップレベル）でのみ使えます"
                            .to_string(),
                    );
                }
                self.expr_type(v, sc, ctx)
            }
            Node::Lambda {
                name,
                params,
                param_types,
                return_type,
                body,
                async_,
            } => self.lambda_type(
                name,
                params,
                param_types,
                return_type,
                body,
                *async_,
                sc,
                ctx,
            ),
            Node::CallExpr { fn_, args } => {
                self.expr_type(fn_, sc, ctx)?;
                self.arg_types(args, sc, ctx)?;
                Ok("unknown".to_string())
            }
            Node::Call {
                name,
                args,
                type_args,
            } => self.call_type(name, args, type_args, sc, ctx),
            Node::Member { obj, name } => self.member_type(obj, name, sc, ctx),
            Node::MethodCall {
                obj,
                name,
                args,
                type_args,
            } => self.method_call_type(obj, name, args, type_args, sc, ctx),
            _ => Ok("unknown".to_string()),
        }
    }

    // 💡 binary_type は二項演算の検査と結果型の推定
    fn binary_type(
        &mut self,
        op: &str,
        l: &Node,
        r: &Node,
        sc: &ScopeRef,
        ctx: &CheckCtx,
    ) -> Result<String, String> {
        let lt = self.expr_type(l, sc, ctx)?;
        let rt = self.expr_type(r, sc, ctx)?;
        match op {
            "&&" | "||" | "==" | "!=" => Ok("bool".to_string()),
            "<" | "<=" | ">" | ">=" => Ok("bool".to_string()),
            "+" => {
                if lt == "string" || rt == "string" {
                    return Ok("string".to_string());
                }
                if is_numeric(&lt) && is_numeric(&rt) {
                    return Ok(unify_elem(&lt, &rt));
                }
                if lt != "unknown" && rt != "unknown" && lt != "any" && rt != "any" {
                    return Err(format!("{} と {} は加算できません", lt, rt));
                }
                Ok("unknown".to_string())
            }
            "-" | "*" | "/" | "%" => {
                if is_numeric(&lt) && is_numeric(&rt) {
                    if op == "/" {
                        return Ok("float".to_string());
                    }
                    return Ok(unify_elem(&lt, &rt));
                }
                if lt != "unknown"
                    && rt != "unknown"
                    && lt != "any"
                    && rt != "any"
                    && !ctx.type_params.contains(&lt)
                    && !ctx.type_params.contains(&rt)
                {
                    return Err(format!("{} と {} には演算子 {} を使えません", lt, rt, op));
                }
                Ok("unknown".to_string())
            }
            _ => Ok("unknown".to_string()),
        }
    }

    // 💡 call_type は関数呼び出し・クラス生成・組み込み関数の検査と戻り値型推定
    fn call_type(
        &mut self,
        name: &str,
        args: &[Node],
        type_args: &[String],
        sc: &ScopeRef,
        ctx: &CheckCtx,
    ) -> Result<String, String> {
        let arg_types = self.arg_types(args, sc, ctx)?;
        // 💡 同名のローカル変数（ラムダ等）があれば値呼び出しとして扱う
        if scope_lookup(sc, name).is_some() {
            for ta in type_args {
                self.check_type_name(ta, &ctx.type_params)?;
            }
            return Ok("unknown".to_string());
        }
        match name {
            "print" => return Ok("null".to_string()),
            "len" => {
                check_arg_count("len", 1, args.len())?;
                return Ok("int".to_string());
            }
            "range" => {
                check_arg_count("range", 1, args.len())?;
                return Ok("list<int>".to_string());
            }
            "str" => {
                check_arg_count("str", 1, args.len())?;
                return Ok("string".to_string());
            }
            "int" => {
                check_arg_count("int", 1, args.len())?;
                return Ok("int".to_string());
            }
            "push" => {
                check_arg_count("push", 2, args.len())?;
                return Ok(arg_types[0].clone());
            }
            _ => {}
        }
        if let Some(cls) = self.classes.get(name).cloned() {
            let mut param_types: Vec<String> = Vec::new();
            let mut init_found: Option<(Rc<FnDecl>, Rc<ClassDecl>)> = None;
            match self.find_method(&cls, "init") {
                Some((init, defining)) => {
                    check_arg_count(&cls.name, init.params.len(), args.len())?;
                    self.check_private_access(&defining, &init.visibility, "init", ctx)?;
                    param_types = init.param_types.clone();
                    init_found = Some((init, defining));
                }
                None => {
                    if !args.is_empty() {
                        return Err(format!("クラス {} には init がありません", cls.name));
                    }
                }
            }
            if let Some((init, defining)) = &init_found {
                for (i, param) in init.params.iter().enumerate() {
                    if (i >= param_types.len() || param_types[i].is_empty())
                        && i < arg_types.len()
                    {
                        self.record_param_inferred(
                            &format!("{}.init.{}", defining.name, param),
                            &arg_types[i].clone(),
                        );
                    }
                }
            }
            let bindings = self.check_call_args(
                &cls.name,
                &cls.type_params,
                type_args,
                &param_types,
                &arg_types,
                ctx,
            )?;
            if cls.type_params.is_empty() {
                return Ok(cls.name.clone());
            }
            let mut bound_args: Vec<String> = Vec::with_capacity(cls.type_params.len());
            for tp in &cls.type_params {
                match bindings.get(tp) {
                    Some(bound) => bound_args.push(bound.clone()),
                    None => bound_args.push("unknown".to_string()),
                }
            }
            return Ok(format!("{}<{}>", cls.name, bound_args.join(",")));
        }
        if let Some(f) = self.fns.get(name).cloned() {
            check_arg_count(&f.name, f.params.len(), args.len())?;
            let bindings = self.check_call_args(
                &f.name,
                &f.type_params,
                type_args,
                &f.param_types,
                &arg_types,
                ctx,
            )?;
            for (i, param) in f.params.iter().enumerate() {
                if (i >= f.param_types.len() || f.param_types[i].is_empty())
                    && i < arg_types.len()
                {
                    self.record_param_inferred(
                        &format!("{}.{}", f.name, param),
                        &arg_types[i].clone(),
                    );
                }
            }
            if !f.return_type.is_empty() {
                return Ok(subst_type(&f.return_type, &bindings));
            }
            let inferred = self.infer_return(&f);
            return Ok(subst_type(&inferred, &bindings));
        }
        if !type_args.is_empty() {
            return Err(format!(
                "未定義の関数・クラスへ型引数は書けません: {}",
                name
            ));
        }
        Ok("unknown".to_string())
    }

    // 💡 infer_return は return 文から戻り値型を推定する（注釈なし関数用）
    fn infer_return(&mut self, f: &Rc<FnDecl>) -> String {
        if let Some(t) = self.return_cache.get(&f.name) {
            return t.clone();
        }
        if self.return_busy.contains(&f.name) {
            return "unknown".to_string();
        }
        self.return_busy.insert(f.name.clone());
        let mut result = self.infer_return_with(f, &f.name.clone(), None);
        self.return_busy.remove(&f.name);
        if result.is_empty() {
            result = "null".to_string();
        }
        self.return_cache.insert(f.name.clone(), result.clone());
        result
    }

    // 💡 infer_return_with は引数推定型とローカル型を追いながら戻り値型を推定する。
    // qual は推定キー接頭辞（"fn" / "Class.method"）、cls はメソッドの所属クラス。
    fn infer_return_with(
        &mut self,
        f: &Rc<FnDecl>,
        qual: &str,
        cls: Option<&Rc<ClassDecl>>,
    ) -> String {
        let key = qual.to_string();
        if self.return_busy.contains(&key) && cls.is_some() {
            return "unknown".to_string();
        }
        let sc = new_scope(None);
        for (i, p) in f.params.iter().enumerate() {
            let typ = if i < f.param_types.len() && !f.param_types[i].is_empty() {
                normalize_type(&f.param_types[i])
            } else if let Some(t) = self.inferred.get(&format!("{}.{}", qual, p)) {
                t.clone()
            } else {
                "unknown".to_string()
            };
            scope_set(&sc, p, &typ, false);
        }
        let mut tp = type_param_set(&f.type_params);
        if let Some(cls) = cls {
            for p in &cls.type_params {
                tp.insert(p.clone());
            }
        }
        let ctx = CheckCtx {
            type_params: tp,
            caller_class: cls.cloned(),
            ..CheckCtx::default()
        };
        let mut result = String::new();
        if cls.is_some() {
            self.return_busy.insert(key.clone());
        }
        self.walk_returns(&f.body, &sc, &ctx, &mut result);
        if cls.is_some() {
            self.return_busy.remove(&key);
        }
        if result.is_empty() {
            return "null".to_string();
        }
        result
    }

    // 💡 walk_returns は return 文を再帰的に辿って戻り値型を統合する（検査エラーは無視）
    fn walk_returns(&mut self, stmts: &[Node], sc: &ScopeRef, ctx: &CheckCtx, result: &mut String) {
        for s in stmts {
            match s {
                Node::Let {
                    name, val, type_, ..
                } => {
                    let mut t = self
                        .expr_type(val, sc, ctx)
                        .unwrap_or_else(|_| "unknown".to_string());
                    if !type_.is_empty() {
                        t = normalize_type(type_);
                    }
                    scope_set(sc, name, &t, !type_.is_empty());
                }
                Node::Assign { target, val } => {
                    let t = self
                        .expr_type(val, sc, ctx)
                        .unwrap_or_else(|_| "unknown".to_string());
                    if let Node::Ident(id) = target.as_ref() {
                        if !scope_assign_existing(sc, id, &t) {
                            scope_set(sc, id, &t, false);
                        }
                    }
                }
                Node::Return { val } => {
                    let got = match val {
                        Some(v) => self.expr_type(v, sc, ctx),
                        None => Ok("unknown".to_string()),
                    };
                    if let Ok(t) = got {
                        *result = crate::runtimecheck::unify_type(result, &t);
                    }
                }
                Node::If { cond, then, else_ } => {
                    let _ = self.expr_type(cond, sc, ctx);
                    self.walk_returns(then, sc, ctx, result);
                    self.walk_returns(else_, sc, ctx, result);
                }
                Node::While { cond, body } => {
                    let _ = self.expr_type(cond, sc, ctx);
                    self.walk_returns(body, sc, ctx, result);
                }
                Node::For { var, iter, body } => {
                    let iter_type = self.expr_type(iter, sc, ctx).unwrap_or_default();
                    let (base, args) = type_base_args(&iter_type);
                    let elem = if base == "list" && !args.is_empty() {
                        args[0].clone()
                    } else {
                        "unknown".to_string()
                    };
                    scope_set(sc, var, &elem, false);
                    self.walk_returns(body, sc, ctx, result);
                }
                Node::Try {
                    body,
                    catch,
                    catch_var,
                    finally,
                    ..
                } => {
                    self.walk_returns(body, sc, ctx, result);
                    if !catch_var.is_empty() {
                        scope_set(sc, catch_var, "unknown", false);
                    }
                    self.walk_returns(catch, sc, ctx, result);
                    self.walk_returns(finally, sc, ctx, result);
                }
                Node::ExprStmt { val } => {
                    let _ = self.expr_type(val, sc, ctx);
                }
                _ => {}
            }
        }
    }

    // 💡 walk_returns_simple はメソッド戻り値推定用の単純走査（Go版 checkMethodArgsBound と同じ）
    fn walk_returns_simple(
        &mut self,
        stmts: &[Node],
        sc: &ScopeRef,
        ctx: &CheckCtx,
        result: &mut String,
    ) {
        for s in stmts {
            match s {
                Node::Return { val } => {
                    let got = match val {
                        Some(v) => self.expr_type(v, sc, ctx),
                        None => Ok("unknown".to_string()),
                    };
                    if let Ok(t) = got {
                        *result = unify_elem(result, &t);
                    }
                }
                Node::If { then, else_, .. } => {
                    self.walk_returns_simple(then, sc, ctx, result);
                    self.walk_returns_simple(else_, sc, ctx, result);
                }
                Node::While { body, .. } => self.walk_returns_simple(body, sc, ctx, result),
                Node::For { body, .. } => self.walk_returns_simple(body, sc, ctx, result),
                Node::Try {
                    body,
                    catch,
                    finally,
                    ..
                } => {
                    self.walk_returns_simple(body, sc, ctx, result);
                    self.walk_returns_simple(catch, sc, ctx, result);
                    self.walk_returns_simple(finally, sc, ctx, result);
                }
                _ => {}
            }
        }
    }

    // 💡 member_type はメンバー参照（静的フィールド・インスタンスフィールド・辞書）の検査
    fn member_type(
        &mut self,
        obj: &Node,
        name: &str,
        sc: &ScopeRef,
        ctx: &CheckCtx,
    ) -> Result<String, String> {
        if let Some(cls) = self.class_ref(obj, sc) {
            match self.find_static_field(&cls, name) {
                None => {
                    if let Some((_, f_def)) = self.find_instance_field(&cls, name) {
                        return Err(format!(
                            "インスタンスフィールド {}.{} へはインスタンス経由でアクセスしてください",
                            f_def.name, name
                        ));
                    }
                    if let Some((m, m_def)) = self.find_method(&cls, name) {
                        if m.static_ {
                            return Err(format!(
                                "静的メソッド {}.{} は {}.{}(...) と呼び出してください",
                                m_def.name, name, cls.name, name
                            ));
                        }
                        return Err(format!(
                            "インスタンスメソッド {}.{} へはインスタンス経由でアクセスしてください",
                            m_def.name, name
                        ));
                    }
                    return Err(format!("未定義の静的フィールド: {}.{}", cls.name, name));
                }
                Some((f, defining)) => {
                    self.check_private_access(&defining, &f.visibility, name, ctx)?;
                    if !f.type_.is_empty() {
                        return Ok(normalize_type(&f.type_));
                    }
                    if let Some(t) = self.inferred.get(&format!("{}.{}", defining.name, name)) {
                        return Ok(t.clone());
                    }
                    return Ok("unknown".to_string());
                }
            }
        }
        if let Node::Ident(id) = obj {
            if id == "this" {
                if ctx.caller_class.is_none() || ctx.in_static {
                    return Err("this はインスタンスメソッド内でのみ使えます".to_string());
                }
                let caller = ctx.caller_class.as_ref().unwrap().clone();
                if let Some((f, defining)) = self.find_instance_field(&caller, name) {
                    self.check_private_access(&defining, &f.visibility, name, ctx)?;
                    if !f.type_.is_empty() {
                        return Ok(normalize_type(&f.type_));
                    }
                    return Ok(self.field_type(&caller, name));
                }
                if let Some((_, defining)) = self.find_static_field(&caller, name) {
                    return Err(format!(
                        "静的フィールド {}.{} へは {}.{} と参照してください",
                        defining.name, name, defining.name, name
                    ));
                }
                return Ok(self.field_type(&caller, name));
            }
        }
        let obj_type = self.expr_type(obj, sc, ctx)?;
        let (base, args) = type_base_args(&obj_type);
        if let Some(cls) = self.classes.get(&base).cloned() {
            if let Some((f, defining)) = self.find_instance_field(&cls, name) {
                self.check_private_access(&defining, &f.visibility, name, ctx)?;
                if !f.type_.is_empty() {
                    return Ok(normalize_type(&f.type_));
                }
                return Ok(self.field_type(&cls, name));
            }
            if let Some((_, defining)) = self.find_static_field(&cls, name) {
                return Err(format!(
                    "静的フィールド {}.{} へは {}.{} と参照してください",
                    defining.name, name, defining.name, name
                ));
            }
            if let Some((_, m_def)) = self.find_method(&cls, name) {
                return Err(format!(
                    "メソッド {}.{} は呼び出し形で使ってください",
                    m_def.name, name
                ));
            }
            return Ok(self.field_type(&cls, name));
        }
        if base == "dict" && args.len() > 1 {
            return Ok(args[1].clone());
        }
        Ok("unknown".to_string())
    }

    // 💡 field_type は継承チェーン上のインスタンスフィールド推定型を返す
    fn field_type(&mut self, cls: &Rc<ClassDecl>, name: &str) -> String {
        for x in self.chain(cls) {
            self.collect_field_types(&x);
            if let Some(fields) = self.field_types.get(&x.name) {
                if let Some(t) = fields.get(name) {
                    if !t.is_empty() {
                        return t.clone();
                    }
                }
            }
        }
        "unknown".to_string()
    }

    // 💡 method_call_type はメソッド呼び出し（静的・インスタンス・super）の検査
    fn method_call_type(
        &mut self,
        obj: &Node,
        name: &str,
        args: &[Node],
        type_args: &[String],
        sc: &ScopeRef,
        ctx: &CheckCtx,
    ) -> Result<String, String> {
        let arg_types = self.arg_types(args, sc, ctx)?;
        // 💡 ClassName.method() は静的メソッド呼び出し
        if let Some(cls) = self.class_ref(obj, sc) {
            if let Some((f, f_def)) = self.find_static_field(&cls, name) {
                // 💡 静的フィールドが保持するラムダの呼び出しを許可する
                self.check_private_access(&f_def, &f.visibility, name, ctx)?;
                return Ok("unknown".to_string());
            }
            let (m, defining) = match self.find_method(&cls, name) {
                Some(found) => found,
                None => {
                    return Err(format!("未定義の静的メソッド: {}.{}", cls.name, name));
                }
            };
            if !m.static_ {
                return Err(format!(
                    "インスタンスメソッド {}.{} へはインスタンス経由でアクセスしてください",
                    defining.name, name
                ));
            }
            self.check_private_access(&defining, &m.visibility, name, ctx)?;
            return self.check_method_args_bound(
                &cls,
                &m,
                &defining,
                args.len(),
                type_args,
                &arg_types,
                ctx,
                &HashMap::new(),
            );
        }
        let is_super = matches!(obj, Node::Ident(id) if id == "super");
        if is_super && ctx.in_lambda {
            return Err("super はラムダ内では使えません".to_string());
        }
        let (cls, recv_type) = self.receiver_class(obj, sc, ctx)?;
        let cls = match cls {
            Some(c) => c,
            // 💡 レシーバ型不明（辞書・unknown 等）は緩く通す
            None => {
                let _ = recv_type;
                return Ok("unknown".to_string());
            }
        };
        // 💡 宣言フィールドがある場合は、保持するラムダを優先して呼ぶ意味論にする
        if let Some((f, f_def)) = self.find_instance_field(&cls, name) {
            self.check_private_access(&f_def, &f.visibility, name, ctx)?;
            return Ok("unknown".to_string());
        }
        let (m, defining) = match self.find_method(&cls, name) {
            Some(found) => found,
            None => return Err(format!("未定義のメソッド: {}.{}", cls.name, name)),
        };
        if is_super && ctx.in_static {
            if !m.static_ {
                return Err(format!(
                    "静的メソッド内から super.{}（インスタンスメソッド）は呼べません",
                    name
                ));
            }
        } else if m.static_ {
            return Err(format!(
                "静的メソッド {}.{} は {}.{}(...) と呼び出してください",
                defining.name, name, defining.name, name
            ));
        }
        self.check_private_access(&defining, &m.visibility, name, ctx)?;
        // 💡 レシーバの型引数（Box<int> 等）をクラス型パラメータへ束縛する
        let mut recv_bindings: HashMap<String, String> = HashMap::new();
        let (_, recv_args) = type_base_args(&recv_type);
        if recv_args.len() == cls.type_params.len() {
            for (i, tp) in cls.type_params.iter().enumerate() {
                recv_bindings.insert(tp.clone(), recv_args[i].clone());
            }
        }
        self.check_method_args_bound(
            &cls,
            &m,
            &defining,
            args.len(),
            type_args,
            &arg_types,
            ctx,
            &recv_bindings,
        )
    }

    // 💡 check_method_args_bound はメソッド引数の検査と戻り値型の推定（レシーバ束縛付き）
    fn check_method_args_bound(
        &mut self,
        _cls: &Rc<ClassDecl>,
        m: &Rc<FnDecl>,
        defining: &Rc<ClassDecl>,
        arg_count: usize,
        type_args: &[String],
        arg_types: &[String],
        ctx: &CheckCtx,
        recv_bindings: &HashMap<String, String>,
    ) -> Result<String, String> {
        let what = format!("{}.{}", defining.name, m.name);
        check_arg_count(&what, m.params.len(), arg_count)?;
        // 💡 クラス型パラメータはレシーバ束縛で、メソッド型パラメータは型引数・実引数で検査する
        // 💡 メソッド側注釈中のクラス型パラメータは先に置換してから照合する
        let param_types: Vec<String> = m
            .param_types
            .iter()
            .map(|pt| subst_type(pt, recv_bindings))
            .collect();
        let mut bindings = self.check_call_args(
            &what,
            &m.type_params,
            type_args,
            &param_types,
            arg_types,
            ctx,
        )?;
        for (i, param) in m.params.iter().enumerate() {
            if (i >= m.param_types.len() || m.param_types[i].is_empty())
                && i < arg_types.len()
            {
                self.record_param_inferred(
                    &format!("{}.{}", what, param),
                    &arg_types[i].clone(),
                );
            }
        }
        for (k, v) in recv_bindings {
            bindings.entry(k.clone()).or_insert_with(|| v.clone());
        }
        if !m.return_type.is_empty() {
            return Ok(subst_type(&m.return_type, &bindings));
        }
        // 💡 戻り値注釈が無ければ本体の return から単純推定する
        let sc = new_scope(None);
        for (i, p) in m.params.iter().enumerate() {
            let typ = if i < param_types.len() && !param_types[i].is_empty() {
                param_types[i].clone()
            } else {
                "unknown".to_string()
            };
            scope_set(&sc, p, &typ, false);
        }
        let mut tp_names: Vec<String> = defining.type_params.clone();
        tp_names.extend(m.type_params.iter().cloned());
        let mctx = CheckCtx {
            caller_class: Some(defining.clone()),
            in_static: m.static_,
            type_params: type_param_set(&tp_names),
            ..CheckCtx::default()
        };
        // 💡 自己再帰メソッドの無限推定を避ける
        let key = format!("{}.{}", defining.name, m.name);
        if self.return_busy.contains(&key) {
            return Ok("unknown".to_string());
        }
        self.return_busy.insert(key.clone());
        let mut result = String::new();
        self.walk_returns_simple(&m.body, &sc, &mctx, &mut result);
        self.return_busy.remove(&key);
        if result.is_empty() {
            result = "null".to_string();
        }
        Ok(subst_type(&result, &bindings))
    }

    // 💡 lambda_type はラムダ本体を検査する（キャプチャ変数は外側スコープで解決する）
    #[allow(clippy::too_many_arguments)]
    fn lambda_type(
        &mut self,
        name: &str,
        params: &[String],
        param_types: &[String],
        return_type: &str,
        body: &[Node],
        async_: bool,
        sc: &ScopeRef,
        ctx: &CheckCtx,
    ) -> Result<String, String> {
        for pt in param_types {
            self.check_type_name(pt, &ctx.type_params)?;
        }
        self.check_type_name(return_type, &ctx.type_params)?;
        let child = new_scope(Some(sc.clone()));
        if !name.is_empty() {
            scope_set(&child, name, "unknown", false);
        }
        for (i, param) in params.iter().enumerate() {
            let typ = if i < param_types.len() && !param_types[i].is_empty() {
                normalize_type(&param_types[i])
            } else {
                "unknown".to_string()
            };
            scope_set(&child, param, &typ, typ != "unknown");
        }
        let mut lctx = ctx.clone();
        lctx.loop_depth = 0;
        lctx.can_return = true;
        lctx.await_allowed = async_;
        lctx.in_lambda = true;
        lctx.nested = true;
        lctx.return_type = return_type.to_string();
        lctx.fn_name = "lambda".to_string();
        lctx.qual_prefix = String::new();
        self.walk_stmts(body, &child, &lctx)?;
        Ok("unknown".to_string())
    }
}
