// 📌 UniLang インタプリタ（Go版 interp.go の移植）
use crate::ast::{ClassDecl, FnDecl, InstanceField, Node, Program, StaticField};
use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::fmt;
use std::rc::Rc;

// 📌 実行時の値
#[derive(Clone)]
pub enum Value {
    Null,
    Num(f64),
    Str(String),
    Bool(bool),
    List(Rc<RefCell<Vec<Value>>>),
    Map(Rc<RefCell<OrderedMap>>),
    Instance(Rc<Instance>),
    Task(Rc<Task>),
    Super(Rc<SuperRef>),
}

// 💡 Debug表示は stringify に寄せる（タスク等も読める形にする）
impl fmt::Debug for Value {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", stringify(self))
    }
}

// 💡 等価性は言語の == と同じく stringify 比較にする
impl PartialEq for Value {
    fn eq(&self, other: &Self) -> bool {
        stringify(self) == stringify(other)
    }
}

// 📌 順序保持マップ
#[derive(Clone, Debug)]
pub struct OrderedMap {
    pub keys: Vec<String>,
    pub vals: HashMap<String, Value>,
}

impl OrderedMap {
    pub fn new() -> Self {
        OrderedMap {
            keys: Vec::new(),
            vals: HashMap::new(),
        }
    }

    pub fn get(&self, key: &str) -> Option<&Value> {
        self.vals.get(key)
    }

    // 💡 取得値を所有権ごと取り出す補助
    pub fn get_cloned(&self, key: &str) -> Option<Value> {
        self.vals.get(key).cloned()
    }

    // 💡 set は新規キーのときだけ末尾へ追加し、既存キーの順序を保つ
    pub fn set(&mut self, key: impl Into<String>, val: Value) {
        let key = key.into();
        if !self.vals.contains_key(&key) {
            self.keys.push(key.clone());
        }
        self.vals.insert(key, val);
    }
}

impl Default for OrderedMap {
    fn default() -> Self {
        Self::new()
    }
}

// 📌 クラスインスタンス
#[derive(Clone)]
pub struct Instance {
    pub class: Rc<ClassDecl>,
    pub fields: Rc<RefCell<OrderedMap>>,
    // 💡 privates は private インスタンスフィールドの値（キー "定義クラス.名前"）。
    // 公開フィールドと分けることで表示・len へ漏らさない。
    pub privates: Rc<RefCell<HashMap<String, Value>>>,
    // 💡 type_args は生成時の型引数（束縛解決済み、実行時検査用）
    pub type_args: RefCell<Vec<String>>,
}

impl Instance {
    pub fn new(class: Rc<ClassDecl>) -> Self {
        Instance {
            class,
            fields: Rc::new(RefCell::new(OrderedMap::new())),
            privates: Rc::new(RefCell::new(HashMap::new())),
            type_args: RefCell::new(Vec::new()),
        }
    }
}

impl fmt::Debug for Instance {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{}({})",
            self.class.name,
            stringify_map(&self.fields.borrow())
        )
    }
}

// 📌 内部エラー（throwされた値と通常エラーを区別する）
#[derive(Clone)]
pub(crate) enum EvalError {
    Msg(String),
    Thrown(Value),
}

impl EvalError {
    pub(crate) fn msg(s: impl Into<String>) -> Self {
        EvalError::Msg(s.into())
    }
}

// 💡 throwの文字列化はGo版 thrownError と同じ文面にする
impl fmt::Display for EvalError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            EvalError::Msg(s) => write!(f, "{}", s),
            EvalError::Thrown(v) => write!(f, "未捕捉の例外: {}", stringify(v)),
        }
    }
}

type EvalResult<T> = Result<T, EvalError>;

// 📌 async関数の遅延実行タスク（awaitで初めて実行し結果をキャッシュする）
pub struct Task {
    run: RefCell<Option<Box<dyn FnOnce() -> EvalResult<Value>>>>,
    cache: RefCell<Option<EvalResult<Value>>>,
}

impl Task {
    // 💡 文字列エラーを返すクロージャからタスクを作る
    pub fn new<F>(run: F) -> Self
    where
        F: FnOnce() -> Result<Value, String> + 'static,
    {
        Self::from_internal(move || run().map_err(EvalError::msg))
    }

    fn from_internal<F>(run: F) -> Self
    where
        F: FnOnce() -> EvalResult<Value> + 'static,
    {
        Task {
            run: RefCell::new(Some(Box::new(run))),
            cache: RefCell::new(None),
        }
    }

    // 💡 await_task は遅延実行を走らせ、結果をキャッシュして返す
    pub fn await_task(&self) -> Result<Value, String> {
        self.await_internal().map_err(|e| e.to_string())
    }

    // 💡 内部用awaitはthrowされた値を保持したまま返す（try/catch用）
    fn await_internal(&self) -> EvalResult<Value> {
        if let Some(cached) = self.cache.borrow().as_ref() {
            return cached.clone();
        }
        let run = self.run.borrow_mut().take();
        match run {
            Some(run) => {
                let result = run();
                *self.cache.borrow_mut() = Some(result.clone());
                result
            }
            None => Err(EvalError::msg("タスクは実行中です")),
        }
    }
}

impl fmt::Debug for Task {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "<task>")
    }
}

// 📌 super参照（親クラスのメソッド解決起点）
#[derive(Clone)]
pub struct SuperRef {
    pub inst: Rc<Instance>,
    pub class: Rc<ClassDecl>,
}

impl fmt::Debug for SuperRef {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "<super>")
    }
}

// 💡 静的メソッド内のsuperはインスタンスを持てないため、ダミーのフィールド印で表す
const STATIC_SUPER_MARKER: &str = "\0static-super";

// 📌 実行環境（定義表・静的領域・出力はRcで全環境に共有する）
#[derive(Clone)]
pub struct Env {
    pub vars: HashMap<String, Value>,
    pub order: Vec<String>,
    pub parent: Option<Rc<RefCell<Env>>>,
    pub fns: Rc<RefCell<HashMap<String, Rc<FnDecl>>>>,
    pub classes: Rc<RefCell<HashMap<String, Rc<ClassDecl>>>>,
    pub statics: Rc<RefCell<HashMap<String, Rc<RefCell<OrderedMap>>>>>,
    pub out: Rc<RefCell<String>>,
    // 💡 caller_class は実行中メソッドの定義クラス（private検査用、クラス外はNone）
    pub caller_class: Option<Rc<ClassDecl>>,
    // 💡 var_types は注釈で強制される変数型（代入時に実行時検査する）
    pub var_types: HashMap<String, String>,
    // 💡 known_types は推定で分かる変数型（添字代入・push の検査用、再代入で更新）
    pub known_types: HashMap<String, String>,
    // 💡 type_bindings は実行中ジェネリクスの型パラメータ束縛
    pub type_bindings: HashMap<String, String>,
    // 💡 return_type は実行中関数・メソッドの戻り値型（束縛置換済み）
    pub return_type: String,
}

impl Env {
    pub fn new() -> Self {
        Env {
            vars: HashMap::new(),
            order: Vec::new(),
            parent: None,
            fns: Rc::new(RefCell::new(HashMap::new())),
            classes: Rc::new(RefCell::new(HashMap::new())),
            statics: Rc::new(RefCell::new(HashMap::new())),
            out: Rc::new(RefCell::new(String::new())),
            caller_class: None,
            var_types: HashMap::new(),
            known_types: HashMap::new(),
            type_bindings: HashMap::new(),
            return_type: String::new(),
        }
    }

    // 💡 set は現環境へ代入し、新規名だけ order へ追加する
    pub fn set(&mut self, name: impl Into<String>, val: Value) {
        let name = name.into();
        if !self.vars.contains_key(&name) {
            self.order.push(name.clone());
        }
        self.vars.insert(name, val);
    }

    // 💡 get は親環境まで辿って変数を探す
    pub fn get(&self, name: &str) -> Option<Value> {
        if let Some(v) = self.vars.get(name) {
            return Some(v.clone());
        }
        match &self.parent {
            Some(parent) => parent.borrow().get(name),
            None => None,
        }
    }

    // 💡 assign は変数が定義された環境まで遡って代入する
    pub fn assign(&mut self, name: &str, val: Value) -> bool {
        if let Some(slot) = self.vars.get_mut(name) {
            *slot = val;
            return true;
        }
        match &self.parent {
            Some(parent) => parent.borrow_mut().assign(name, val),
            None => false,
        }
    }

    // 💡 assign_in_place は代入しつつ、変数を所有する環境の known_types も更新する
    fn assign_and_update_known(
        &mut self,
        name: &str,
        val: Value,
        update_known: Option<&str>,
    ) -> bool {
        if let Some(slot) = self.vars.get_mut(name) {
            *slot = val;
            if let Some(known) = update_known {
                if !known.is_empty() {
                    if let Some(kt) = self.known_types.get_mut(name) {
                        if kt.as_str() != known {
                            kt.clear();
                            kt.push_str(known);
                        }
                    } else {
                        self.known_types.insert(name.to_string(), known.to_string());
                    }
                } else {
                    self.known_types.remove(name);
                }
            }
            return true;
        }
        match &self.parent {
            Some(parent) => parent
                .borrow_mut()
                .assign_and_update_known(name, val, update_known),
            None => false,
        }
    }
}

impl Default for Env {
    fn default() -> Self {
        Self::new()
    }
}

impl fmt::Debug for Env {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Env")
            .field("vars", &self.vars)
            .field("order", &self.order)
            .field(
                "caller_class",
                &self.caller_class.as_ref().map(|c| c.name.clone()),
            )
            .finish()
    }
}

// 💡 実行中は環境をRcで共有し、タスクの遅延実行からも捕捉できるようにする
type EnvRef = Rc<RefCell<Env>>;

// 💡 child_env は関数・メソッド呼び出し用の子環境を作る（定義表と静的領域は共有）
fn child_env(parent: &EnvRef) -> EnvRef {
    let (fns, classes, statics, out) = {
        let p = parent.borrow();
        (
            p.fns.clone(),
            p.classes.clone(),
            p.statics.clone(),
            p.out.clone(),
        )
    };
    Rc::new(RefCell::new(Env {
        vars: HashMap::new(),
        order: Vec::new(),
        parent: Some(parent.clone()),
        fns,
        classes,
        statics,
        out,
        caller_class: None,
        var_types: HashMap::new(),
        known_types: HashMap::new(),
        type_bindings: HashMap::new(),
        return_type: String::new(),
    }))
}

fn env_get(env: &EnvRef, name: &str) -> Option<Value> {
    env.borrow().get(name)
}

fn env_set(env: &EnvRef, name: &str, val: Value) {
    let mut e = env.borrow_mut();
    if let Some(slot) = e.vars.get_mut(name) {
        *slot = val;
        return;
    }
    let owned = name.to_string();
    e.order.push(owned.clone());
    e.vars.insert(owned, val);
}

// 📌 制御フロー
enum Flow {
    Normal,
    Break,
    Continue,
    Return(Value),
    Throw(Value),
}

// 📌 真偽判定（Go版 truthy と同じ）
pub fn truthy(v: &Value) -> bool {
    match v {
        Value::Null => false,
        Value::Bool(b) => *b,
        Value::Num(n) => *n != 0.0,
        Value::Str(s) => !s.is_empty(),
        _ => true,
    }
}

// 💡 format_num はGo版の整数表示と FormatFloat 'g' 相当を再現する
fn format_num(x: f64) -> String {
    if x.is_nan() {
        return "NaN".to_string();
    }
    if x.is_infinite() {
        return if x > 0.0 { "+Inf" } else { "-Inf" }.to_string();
    }
    if x.fract() == 0.0 {
        if x >= -9223372036854775808.0 && x < 9223372036854775808.0 {
            return format!("{}", x as i64);
        }
        return format!("{:.0}", x);
    }
    if x.abs() < 0.0001 {
        // 💡 小さい数はGo版 'g' 形式の指数表記（e-05等）にする
        let s = format!("{:e}", x);
        if let Some((mantissa, exp)) = s.split_once('e') {
            if let Ok(exp) = exp.parse::<i32>() {
                let sign = if exp < 0 { '-' } else { '+' };
                return format!("{}e{}{:02}", mantissa, sign, exp.abs());
            }
        }
        return s;
    }
    format!("{}", x)
}

// 📌 文字列化（Go版 stringify と同じ）
pub fn stringify(v: &Value) -> String {
    match v {
        Value::Null => "null".to_string(),
        Value::Bool(b) => if *b { "true" } else { "false" }.to_string(),
        Value::Num(n) => format_num(*n),
        Value::Str(s) => s.clone(),
        Value::List(list) => {
            let parts: Vec<String> = list.borrow().iter().map(stringify).collect();
            format!("[{}]", parts.join(", "))
        }
        Value::Map(map) => stringify_map(&map.borrow()),
        Value::Instance(inst) => stringify_map(&inst.fields.borrow()),
        Value::Task(_) => "<task>".to_string(),
        Value::Super(_) => "<super>".to_string(),
    }
}

fn stringify_map(map: &OrderedMap) -> String {
    if map.vals.contains_key(crate::transform::LAMBDA_KEY)
        && map.vals.contains_key(crate::transform::ENV_KEY)
    {
        return "<lambda>".to_string();
    }
    let parts: Vec<String> = map
        .keys
        .iter()
        .filter(|k| !k.starts_with("_uni_priv_"))
        .map(|k| {
            let v = map.vals.get(k).cloned().unwrap_or(Value::Null);
            format!("{}: {}", k, stringify(&v))
        })
        .collect();
    format!("{{{}}}", parts.join(", "))
}

// 💡 as_num は数値でない値への数値演算をエラーにする（Go版はpanic）
fn as_num(v: &Value) -> EvalResult<f64> {
    match v {
        Value::Num(n) => Ok(*n),
        _ => Err(EvalError::msg(format!(
            "数値ではありません: {}",
            stringify(v)
        ))),
    }
}

// 💡 index_of は添字を切り捨てて範囲検査する（Go版はpanic）
fn index_of(v: &Value) -> EvalResult<usize> {
    let n = as_num(v)?.trunc();
    if n < 0.0 || n > usize::MAX as f64 {
        return Err(EvalError::msg(format!(
            "添字が範囲外です: {}",
            format_num(n)
        )));
    }
    Ok(n as usize)
}


// 💡 classes_map は現在のクラス表を複製して返す（実行時検査用）
fn classes_map(env: &EnvRef) -> HashMap<String, Rc<ClassDecl>> {
    env.borrow().classes.borrow().clone()
}

// 💡 lookup_var_type は強制型を親環境まで探す
fn lookup_var_type(env: &EnvRef, name: &str) -> Option<String> {
    let (found, parent) = {
        let e = env.borrow();
        (e.var_types.get(name).cloned(), e.parent.clone())
    };
    if found.is_some() {
        return found;
    }
    parent.and_then(|p| lookup_var_type(&p, name))
}

fn lookup_known_type(env: &EnvRef, name: &str) -> String {
    let (known, var, parent) = {
        let e = env.borrow();
        (
            e.known_types.get(name).cloned(),
            e.var_types.get(name).cloned(),
            e.parent.clone(),
        )
    };
    if let Some(t) = known {
        return t;
    }
    if let Some(t) = var {
        return t;
    }
    match parent {
        Some(p) => lookup_known_type(&p, name),
        None => String::new(),
    }
}

// 💡 resolve_type は型名中の型パラメータを現在の束縛で解決する
fn resolve_type(env: &EnvRef, t: &str) -> String {
    crate::typecheck::subst_type(t, &env.borrow().type_bindings)
}

// 💡 check_resolved は解決済み型で値を検査する（未解決型パラメータは通す）
fn check_resolved(env: &EnvRef, v: &Value, want: &str) -> EvalResult<()> {
    if want.is_empty() {
        return Ok(());
    }
    crate::runtimecheck::check_value_type(v, want, &classes_map(env), &all_type_param_set(env))
}

fn all_type_param_set(env: &EnvRef) -> HashSet<String> {
    let mut out = HashSet::new();
    {
        let classes = env.borrow().classes.clone();
        for cls in classes.borrow().values() {
            for tp in &cls.type_params {
                out.insert(tp.clone());
            }
            for m in &cls.methods {
                for tp in &m.type_params {
                    out.insert(tp.clone());
                }
            }
        }
    }
    {
        let fns = env.borrow().fns.clone();
        for f in fns.borrow().values() {
            for tp in &f.type_params {
                out.insert(tp.clone());
            }
        }
    }
    out
}

// 💡 estimate_known_type は式の推定型を返す（添字代入・push・別名の検査用）
fn estimate_known_type(env: &EnvRef, n: &Node) -> String {
    use crate::runtimecheck::{enforced_field_types, infer_type_from_value, unify_type};
    use crate::typecheck::{is_numeric, normalize_type, num_type, subst_type, type_base_args, unify_elem};
    match n {
        Node::Num(v) => num_type(*v),
        Node::Str(_) => "string".to_string(),
        Node::Bool(_) => "bool".to_string(),
        Node::Null => "null".to_string(),
        Node::Ident(name) => {
            if name == "this" {
                if let Some(Value::Instance(inst)) = env_get(env, "this") {
                    return infer_type_from_value(&Value::Instance(inst));
                }
                return String::new();
            }
            lookup_known_type(env, name)
        }
        Node::List(elems) => {
            let mut elem = String::new();
            for el in elems {
                elem = unify_type(&elem, &estimate_known_type(env, el));
            }
            if elem.is_empty() || elem == "unknown" {
                "list".to_string()
            } else {
                format!("list<{}>", elem)
            }
        }
        Node::Dict { .. } => {
            // 💡 辞書リテラルは異種値を持ちうるため値型を推定しない
            "dict".to_string()
        }
        Node::Index { obj, .. } => {
            let (base, args) = type_base_args(&estimate_known_type(env, obj));
            if base == "list" && !args.is_empty() {
                return args[0].clone();
            }
            if base == "dict" && args.len() > 1 {
                return args[1].clone();
            }
            if base == "string" {
                return "string".to_string();
            }
            String::new()
        }
        Node::Member { obj, name } => {
            if let Some(cls) = class_ref(env, obj) {
                if let Some((f, _)) = find_static_field(env, &cls, name) {
                    if !f.type_.is_empty() {
                        return normalize_type(&f.type_);
                    }
                }
                return String::new();
            }
            let obj_type = estimate_known_type(env, obj);
            let (base, args) = type_base_args(&obj_type);
            let classes = classes_map(env);
            if let Some(cls) = classes.get(&base) {
                let mut bindings: HashMap<String, String> = HashMap::new();
                for (i, tp) in cls.type_params.iter().enumerate() {
                    if i < args.len() {
                        bindings.insert(tp.clone(), args[i].clone());
                    }
                }
                if let Some(ft) = enforced_field_types(cls, &classes).get(name) {
                    return subst_type(ft, &bindings);
                }
            }
            if base == "dict" && args.len() > 1 {
                return args[1].clone();
            }
            String::new()
        }
        Node::Call { name, args, type_args } => {
            match name.as_str() {
                "len" | "int" => return "int".to_string(),
                "str" => return "string".to_string(),
                "range" => return "list<int>".to_string(),
                "push" => {
                    if !args.is_empty() {
                        return estimate_known_type(env, &args[0]);
                    }
                }
                _ => {}
            }
            if let Some(cls) = lookup_class(env, name) {
                if cls.type_params.is_empty() {
                    return cls.name.clone();
                }
                let mut targs: Vec<String> = Vec::new();
                for i in 0..cls.type_params.len() {
                    if i < type_args.len() {
                        targs.push(resolve_type(env, &type_args[i]));
                    } else {
                        targs.push("unknown".to_string());
                    }
                }
                return format!("{}<{}>", cls.name, targs.join(","));
            }
            if let Some(f) = lookup_fn(env, name) {
                if !f.return_type.is_empty() {
                    let mut bindings: HashMap<String, String> = HashMap::new();
                    for (i, tp) in f.type_params.iter().enumerate() {
                        if i < type_args.len() {
                            bindings.insert(tp.clone(), resolve_type(env, &type_args[i]));
                        }
                    }
                    return subst_type(&f.return_type, &bindings);
                }
            }
            String::new()
        }
        Node::Binary { op, l, r } => {
            let lt = estimate_known_type(env, l);
            let rt = estimate_known_type(env, r);
            match op.as_str() {
                "&&" | "||" | "==" | "!=" | "<" | "<=" | ">" | ">=" => "bool".to_string(),
                "+" => {
                    if lt == "string" || rt == "string" {
                        "string".to_string()
                    } else if is_numeric(&lt) && is_numeric(&rt) {
                        unify_elem(&lt, &rt)
                    } else {
                        String::new()
                    }
                }
                "-" | "*" | "%" => {
                    if is_numeric(&lt) && is_numeric(&rt) {
                        unify_elem(&lt, &rt)
                    } else {
                        String::new()
                    }
                }
                "/" => {
                    if is_numeric(&lt) && is_numeric(&rt) {
                        "float".to_string()
                    } else {
                        String::new()
                    }
                }
                _ => String::new(),
            }
        }
        Node::Unary { op, v } => {
            if op == "!" {
                "bool".to_string()
            } else {
                estimate_known_type(env, v)
            }
        }
        Node::Await(v) => estimate_known_type(env, v),
        _ => String::new(),
    }
}

fn has_annot(param_types: &[String]) -> bool {
    param_types.iter().any(|pt| !pt.is_empty())
}

// 📌 文の実行
fn exec(env: &EnvRef, stmts: &[Node]) -> EvalResult<Flow> {
    for stmt in stmts {
        match exec_one(env, stmt)? {
            Flow::Normal => {}
            flow => return Ok(flow),
        }
    }
    Ok(Flow::Normal)
}

fn exec_one(env: &EnvRef, stmt: &Node) -> EvalResult<Flow> {
    match stmt {
        Node::Let {
            name,
            val,
            type_,
            ..
        } => {
            let v = eval(env, val)?;
            if !type_.is_empty() {
                let want = resolve_type(env, type_);
                check_resolved(env, &v, &want)?;
                env.borrow_mut().var_types.insert(name.clone(), want.clone());
                env.borrow_mut().known_types.insert(name.clone(), want);
            } else {
                env.borrow_mut().var_types.remove(name);
                let known = estimate_known_type(env, val);
                if !known.is_empty() {
                    env.borrow_mut().known_types.insert(name.clone(), known);
                } else {
                    env.borrow_mut().known_types.remove(name);
                }
            }
            env_set(env, name, v);
            Ok(Flow::Normal)
        }
        Node::Assign { target, val } => {
            // 💡 Go版同様に右辺を先に評価してから代入先を評価する
            let v = eval(env, val)?;
            match target.as_ref() {
                Node::Ident(name) => {
                    let enforced = lookup_var_type(env, name);
                    if let Some(ref want) = enforced {
                        check_resolved(env, &v, want)?;
                    }
                    // 💡 推定型は代入先の環境で更新する（強制型は維持）
                    let known_owned = if enforced.is_none() {
                        Some(estimate_known_type(env, val))
                    } else {
                        None
                    };
                    let assigned = env.borrow_mut().assign_and_update_known(
                        name,
                        v.clone(),
                        known_owned.as_deref(),
                    );
                    if !assigned {
                        env_set(env, name, v);
                        let known = estimate_known_type(env, val);
                        if !known.is_empty() {
                            env.borrow_mut().known_types.insert(name.clone(), known);
                        } else {
                            env.borrow_mut().known_types.remove(name);
                        }
                    }
                    Ok(Flow::Normal)
                }
                Node::Index { obj, idx } => {
                    let obj_node = obj.clone();
                    let obj = eval(env, obj)?;
                    let idx = eval(env, idx)?;
                    {
                        let obj_type = estimate_known_type(env, &obj_node);
                        if !obj_type.is_empty() {
                            let (base, targs) =
                                crate::typecheck::type_base_args(&obj_type);
                            if base == "list" && !targs.is_empty() {
                                check_resolved(env, &v, &targs[0])?;
                            }
                            if base == "dict" && targs.len() > 1 {
                                check_resolved(env, &v, &targs[1])?;
                            }
                        }
                    }
                    match obj {
                        Value::List(list) => {
                            let i = index_of(&idx)?;
                            let mut list = list.borrow_mut();
                            if i >= list.len() {
                                return Err(EvalError::msg(format!("添字が範囲外です: {}", i)));
                            }
                            list[i] = v;
                            Ok(Flow::Normal)
                        }
                        Value::Map(map) => {
                            map.borrow_mut().set(stringify(&idx), v);
                            Ok(Flow::Normal)
                        }
                        _ => Err(EvalError::msg("添字代入できない値です")),
                    }
                }
                Node::Member { obj, name } => {
                    if let Some(cls) = class_ref(env, obj) {
                        set_static_field(env, &cls, name, v)?;
                        return Ok(Flow::Normal);
                    }
                    let obj = eval(env, obj)?;
                    match obj {
                        Value::Instance(inst) => {
                            {
                                let classes = classes_map(env);
                                if let Some(ft) =
                                    crate::runtimecheck::enforced_field_types(&inst.class, &classes)
                                        .get(name)
                                        .cloned()
                                {
                                    // 💡 フィールド型の型パラメータは定義クラス束縛で解決する。
                                    // 定義クラスが親の場合は親束縛も混ぜる。
                                    let mut merged: HashMap<String, String> = HashMap::new();
                                    for cls in class_chain(env, &inst.class) {
                                        if let Some(b) = crate::runtimecheck::class_bindings_for(
                                            &inst, &cls.name, &classes,
                                        ) {
                                            for (k, val) in b {
                                                merged.entry(k).or_insert(val);
                                            }
                                        }
                                    }
                                    let want =
                                        crate::typecheck::subst_type(&ft, &merged);
                                    check_resolved(env, &v, &want)?;
                                }
                            }
                            if let Some((field, defining)) =
                                find_instance_field(env, &inst.class, name)
                            {
                                if field.is_private() {
                                    check_private(env, &defining, &field.visibility, name)?;
                                    inst.privates
                                        .borrow_mut()
                                        .insert(format!("{}.{}", defining.name, name), v);
                                    return Ok(Flow::Normal);
                                }
                            }
                            let has = inst.fields.borrow().vals.contains_key(name);
                            if !has {
                                if let Some((_, defining)) =
                                    find_static_field(env, &inst.class, name)
                                {
                                    return Err(EvalError::msg(format!(
                                        "静的フィールド {}.{} へは {}.{} = ... と代入してください",
                                        defining.name, name, defining.name, name
                                    )));
                                }
                            }
                            inst.fields.borrow_mut().set(name.clone(), v);
                            Ok(Flow::Normal)
                        }
                        Value::Map(map) => {
                            map.borrow_mut().set(name.clone(), v);
                            Ok(Flow::Normal)
                        }
                        _ => Err(EvalError::msg("メンバー代入できない値です")),
                    }
                }
                // 💡 代入先でないノードへの代入はGo版同様に何もしない
                _ => Ok(Flow::Normal),
            }
        }
        Node::ExprStmt { val } => {
            eval(env, val)?;
            Ok(Flow::Normal)
        }
        Node::If { cond, then, else_ } => {
            if truthy(&eval(env, cond)?) {
                exec(env, then)
            } else {
                exec(env, else_)
            }
        }
        Node::While { cond, body } => loop {
            if !truthy(&eval(env, cond)?) {
                return Ok(Flow::Normal);
            }
            match exec(env, body)? {
                Flow::Normal | Flow::Continue => {}
                Flow::Break => return Ok(Flow::Normal),
                flow => return Ok(flow),
            }
        },
        Node::For { var, iter, body } => {
            let elem_type = {
                let iter_type = estimate_known_type(env, iter);
                let (base, targs) = crate::typecheck::type_base_args(&iter_type);
                if base == "list" && !targs.is_empty() {
                    targs[0].clone()
                } else {
                    String::new()
                }
            };
            let iter = eval(env, iter)?;
            let list = match iter {
                Value::List(list) => list,
                _ => return Err(EvalError::msg("forで回せるのはリストです")),
            };
            // 💡 Go版同様に長さは開始時点で固定し、要素は毎回読み直す
            let len = list.borrow().len();
            for i in 0..len {
                let item = match list.borrow().get(i).cloned() {
                    Some(item) => item,
                    None => break,
                };
                if !elem_type.is_empty() {
                    check_resolved(env, &item, &elem_type)?;
                    env.borrow_mut()
                        .known_types
                        .insert(var.clone(), elem_type.clone());
                }
                env_set(env, var, item);
                match exec(env, body)? {
                    Flow::Normal | Flow::Continue => {}
                    Flow::Break => break,
                    flow => return Ok(flow),
                }
            }
            Ok(Flow::Normal)
        }
        Node::Fn(decl) => {
            let fns = env.borrow().fns.clone();
            fns.borrow_mut().insert(decl.name.clone(), decl.clone());
            Ok(Flow::Normal)
        }
        Node::Class(decl) => {
            let classes = env.borrow().classes.clone();
            let prev = classes.borrow().get(&decl.name).cloned();
            if let Some(prev) = prev {
                let mut merged = (*prev).clone();
                crate::lower::merge_class_into(&mut merged, decl);
                classes
                    .borrow_mut()
                    .insert(decl.name.clone(), Rc::new(merged));
                init_statics(env, decl)?;
                return Ok(Flow::Normal);
            }
            classes.borrow_mut().insert(decl.name.clone(), decl.clone());
            init_statics(env, decl)?;
            Ok(Flow::Normal)
        }
        Node::Throw(val) => Ok(Flow::Throw(eval(env, val)?)),
        Node::Try {
            body,
            catch_var,
            catch,
            finally,
            has_catch,
        } => {
            // 💡 関数越しのthrowはエラーとして届くため、どちらもcatchする
            let mut result = match exec(env, body) {
                Ok(Flow::Throw(v)) => {
                    if *has_catch || !catch.is_empty() {
                        if !catch_var.is_empty() {
                            env.borrow_mut().var_types.remove(catch_var);
                            env.borrow_mut().known_types.remove(catch_var);
                            env_set(env, catch_var, v);
                        }
                        exec(env, catch)
                    } else {
                        Ok(Flow::Throw(v))
                    }
                }
                Err(EvalError::Thrown(v)) => {
                    if *has_catch || !catch.is_empty() {
                        if !catch_var.is_empty() {
                            env.borrow_mut().var_types.remove(catch_var);
                            env.borrow_mut().known_types.remove(catch_var);
                            env_set(env, catch_var, v);
                        }
                        exec(env, catch)
                    } else if finally.is_empty() {
                        Err(EvalError::Thrown(v))
                    } else {
                        Ok(Flow::Throw(v))
                    }
                }
                Err(e) => {
                    if finally.is_empty() {
                        return Err(e);
                    }
                    Err(e)
                }
                other => other,
            };
            if !finally.is_empty() {
                match exec(env, finally) {
                    Ok(Flow::Normal) => {}
                    Ok(flow) => result = Ok(flow),
                    Err(e) => result = Err(e),
                }
            }
            result
        }
        Node::Return { val } => {
            let v = match val {
                Some(val) => eval(env, val)?,
                None => Value::Null,
            };
            let return_type = env.borrow().return_type.clone();
            if !return_type.is_empty() {
                check_resolved(env, &v, &return_type)?;
            }
            Ok(Flow::Return(v))
        }
        Node::Break => Ok(Flow::Break),
        Node::Continue => Ok(Flow::Continue),
        // 💡 文でないノードはGo版同様に何もせず進む
        _ => Ok(Flow::Normal),
    }
}

// 📌 式の評価
fn eval(env: &EnvRef, node: &Node) -> EvalResult<Value> {
    match node {
        Node::Num(n) => Ok(Value::Num(*n)),
        Node::Str(s) => Ok(Value::Str(s.clone())),
        Node::Bool(b) => Ok(Value::Bool(*b)),
        Node::Null => Ok(Value::Null),
        Node::Ident(name) => match env_get(env, name) {
            Some(v) => Ok(v),
            None => Err(EvalError::msg(format!("未定義の変数: {}", name))),
        },
        Node::List(elems) => {
            let mut out = Vec::with_capacity(elems.len());
            for el in elems {
                out.push(eval(env, el)?);
            }
            Ok(Value::List(Rc::new(RefCell::new(out))))
        }
        Node::Dict { keys, vals } => {
            let mut map = OrderedMap::new();
            for (k, val) in keys.iter().zip(vals.iter()) {
                let v = eval(env, val)?;
                // 💡 Go版同様に重複キーも keys へそのまま追加する
                map.keys.push(k.clone());
                map.vals.insert(k.clone(), v);
            }
            Ok(Value::Map(Rc::new(RefCell::new(map))))
        }
        Node::Index { obj, idx } => {
            let obj = eval(env, obj)?;
            let idx = eval(env, idx)?;
            match obj {
                Value::List(list) => {
                    if let Value::Num(n) = idx {
                        let i = n as i64;
                        if i >= 0 {
                            if let Some(v) = list.borrow().get(i as usize).cloned() {
                                return Ok(v);
                            }
                        }
                    }
                    Ok(Value::Null)
                }
                Value::Str(s) => {
                    if let Value::Num(n) = idx {
                        let i = n as i64;
                        if i >= 0 {
                            if let Some(c) = s.chars().nth(i as usize) {
                                return Ok(Value::Str(c.to_string()));
                            }
                        }
                    }
                    Ok(Value::Null)
                }
                Value::Map(map) => Ok(map
                    .borrow()
                    .get_cloned(&stringify(&idx))
                    .unwrap_or(Value::Null)),
                Value::Instance(inst) => Ok(inst
                    .fields
                    .borrow()
                    .get_cloned(&stringify(&idx))
                    .unwrap_or(Value::Null)),
                _ => Ok(Value::Null),
            }
        }
        Node::Unary { op, v } => {
            let v = eval(env, v)?;
            if op == "-" {
                Ok(Value::Num(-as_num(&v)?))
            } else {
                Ok(Value::Bool(!truthy(&v)))
            }
        }
        Node::Binary { op, l, r } => binary(env, op, l, r),
        Node::Await(val) => {
            let v = eval(env, val)?;
            match v {
                Value::Task(task) => task.await_internal(),
                v => Ok(v),
            }
        }
        Node::Call {
            name,
            args,
            type_args,
        } => call(env, name, args, type_args),
        Node::Member { obj, name } => {
            if let Some(cls) = class_ref(env, obj) {
                return get_static_field(env, &cls, name);
            }
            let obj = eval(env, obj)?;
            match obj {
                Value::Super(_) => Err(EvalError::msg(format!(
                    "super.{} はメソッド呼び出しでのみ使えます",
                    name
                ))),
                Value::Instance(inst) => {
                    if let Some((field, defining)) = find_instance_field(env, &inst.class, name) {
                        if field.is_private() {
                            check_private(env, &defining, &field.visibility, name)?;
                            let key = format!("{}.{}", defining.name, name);
                            return Ok(inst
                                .privates
                                .borrow()
                                .get(&key)
                                .cloned()
                                .unwrap_or(Value::Null));
                        }
                    }
                    if let Some(v) = inst.fields.borrow().get_cloned(name) {
                        return Ok(v);
                    }
                    if let Some((_, defining)) = find_static_field(env, &inst.class, name) {
                        return Err(EvalError::msg(format!(
                            "静的フィールド {}.{} へは {}.{} と参照してください",
                            defining.name, name, defining.name, name
                        )));
                    }
                    Ok(Value::Null)
                }
                Value::Map(map) => Ok(map.borrow().get_cloned(name).unwrap_or(Value::Null)),
                _ => Ok(Value::Null),
            }
        }
        Node::MethodCall {
            obj,
            name,
            args,
            type_args,
        } => {
            // 💡 ClassName.method() は静的メソッド呼び出し（同名変数があればそちら優先）
            if let Some(cls) = class_ref(env, obj) {
                let args = eval_args(env, args)?;
                return call_static(env, &cls, name, args, type_args);
            }
            let obj = eval(env, obj)?;
            match obj {
                Value::Super(sup) => {
                    let args = eval_args(env, args)?;
                    let parent = match parent_class(env, &sup.class) {
                        Some(parent) => parent,
                        None => {
                            return Err(EvalError::msg(format!(
                                "親クラスがありません: {}",
                                sup.class.name
                            )))
                        }
                    };
                    if is_static_super(&sup) {
                        // 💡 静的メソッド内の super.m() は親の静的メソッドを呼ぶ
                        call_static_from(env, &parent, name, args, type_args)
                    } else {
                        call_method_from(env, &sup.inst, &parent, name, args, type_args)
                    }
                }
                Value::Instance(inst) => {
                    let args = eval_args(env, args)?;
                    call_method(env, &inst, name, args, type_args)
                }
                _ => Err(EvalError::msg(format!(
                    "メソッド呼び出しできない値です: {}",
                    name
                ))),
            }
        }
        _ => Err(EvalError::msg("評価できないノードです")),
    }
}

// 💡 eval_args は引数列を順に評価する
fn eval_args(env: &EnvRef, args: &[Node]) -> EvalResult<Vec<Value>> {
    let mut out = Vec::with_capacity(args.len());
    for arg in args {
        out.push(eval(env, arg)?);
    }
    Ok(out)
}

// 📌 二項演算
fn binary(env: &EnvRef, op: &str, l: &Node, r: &Node) -> EvalResult<Value> {
    if op == "&&" {
        let l = eval(env, l)?;
        if !truthy(&l) {
            return Ok(Value::Bool(false));
        }
        return Ok(Value::Bool(truthy(&eval(env, r)?)));
    }
    if op == "||" {
        let l = eval(env, l)?;
        if truthy(&l) {
            return Ok(Value::Bool(true));
        }
        return Ok(Value::Bool(truthy(&eval(env, r)?)));
    }
    let l = eval(env, l)?;
    let r = eval(env, r)?;
    match op {
        "+" => {
            if matches!(l, Value::Str(_)) || matches!(r, Value::Str(_)) {
                Ok(Value::Str(format!("{}{}", stringify(&l), stringify(&r))))
            } else {
                Ok(Value::Num(as_num(&l)? + as_num(&r)?))
            }
        }
        "-" => Ok(Value::Num(as_num(&l)? - as_num(&r)?)),
        "*" => Ok(Value::Num(as_num(&l)? * as_num(&r)?)),
        "/" => Ok(Value::Num(as_num(&l)? / as_num(&r)?)),
        "%" => Ok(Value::Num(as_num(&l)? % as_num(&r)?)),
        "==" => Ok(Value::Bool(value_eq(&l, &r))),
        "!=" => Ok(Value::Bool(!value_eq(&l, &r))),
        "<" => Ok(Value::Bool(as_num(&l)? < as_num(&r)?)),
        "<=" => Ok(Value::Bool(as_num(&l)? <= as_num(&r)?)),
        ">" => Ok(Value::Bool(as_num(&l)? > as_num(&r)?)),
        ">=" => Ok(Value::Bool(as_num(&l)? >= as_num(&r)?)),
        _ => Err(EvalError::msg(format!("不明な演算子: {}", op))),
    }
}

// 💡 value_eq は stringify 比較と同等の等価判定を高速経路で行う
#[inline]
fn value_eq(l: &Value, r: &Value) -> bool {
    match (l, r) {
        (Value::Null, Value::Null) => true,
        (Value::Bool(a), Value::Bool(b)) => a == b,
        (Value::Num(a), Value::Num(b)) => (a.is_nan() && b.is_nan()) || a == b,
        (Value::Str(a), Value::Str(b)) => a == b,
        (Value::Task(_), Value::Task(_)) => true,
        (Value::Super(_), Value::Super(_)) => true,
        _ => stringify(l) == stringify(r),
    }
}

// 💡 builtin_arg は組み込み関数の引数不足をエラーにする（Go版はpanic）
fn builtin_arg<'a>(name: &str, args: &'a [Value], i: usize) -> EvalResult<&'a Value> {
    match args.get(i) {
        Some(v) => Ok(v),
        None => Err(EvalError::msg(format!("引数が足りません: {}", name))),
    }
}

// 📌 関数・クラス呼び出し
fn call(env: &EnvRef, name: &str, arg_nodes: &[Node], type_args: &[String]) -> EvalResult<Value> {
    // 💡 Go版同様に引数を先に評価してから呼び出し先を解決する
    let args = eval_args(env, arg_nodes)?;
    match name {
        "print" => {
            let parts: Vec<String> = args.iter().map(stringify).collect();
            let out = env.borrow().out.clone();
            out.borrow_mut().push_str(&parts.join(" "));
            out.borrow_mut().push('\n');
            return Ok(Value::Null);
        }
        "len" => {
            let v = builtin_arg(name, &args, 0)?;
            let n = match v {
                Value::List(list) => Some(list.borrow().len()),
                Value::Str(s) => Some(s.chars().count()),
                Value::Map(map) => Some(map.borrow().keys.len()),
                Value::Instance(inst) => Some(inst.fields.borrow().keys.len()),
                // 💡 対象外の型はGo版同様に通常の関数・クラス解決へ落ちる
                _ => None,
            };
            if let Some(n) = n {
                return Ok(Value::Num(n as f64));
            }
        }
        "range" => {
            let n = as_num(builtin_arg(name, &args, 0)?)?.trunc() as i64;
            let mut out = Vec::new();
            let mut i = 0i64;
            while i < n {
                out.push(Value::Num(i as f64));
                i += 1;
            }
            return Ok(Value::List(Rc::new(RefCell::new(out))));
        }
        "str" => {
            return Ok(Value::Str(stringify(builtin_arg(name, &args, 0)?)));
        }
        "int" => {
            let v = builtin_arg(name, &args, 0)?;
            match v {
                Value::Num(n) => return Ok(Value::Num(n.trunc())),
                Value::Str(s) => {
                    return match s.parse::<f64>() {
                        Ok(f) => Ok(Value::Num(f)),
                        // 💡 Go版 strconv.ParseFloat のエラー文面に合わせる
                        Err(_) => Err(EvalError::msg(format!(
                            "strconv.ParseFloat: parsing {:?}: invalid syntax",
                            s
                        ))),
                    };
                }
                // 💡 対象外の型はGo版同様に通常の関数・クラス解決へ落ちる
                _ => {}
            }
        }
        "push" => {
            if args.len() != 2 {
                return Err(EvalError::msg(format!(
                    "push の引数が 2 件ですが、{} 件渡されています",
                    args.len()
                )));
            }
            if !arg_nodes.is_empty() {
                let list_type = estimate_known_type(env, &arg_nodes[0]);
                if !list_type.is_empty() {
                    let (base, targs) = crate::typecheck::type_base_args(&list_type);
                    if base == "list" && !targs.is_empty() {
                        check_resolved(env, &args[1], &targs[0])?;
                    }
                }
            }
            let list = match builtin_arg(name, &args, 0)? {
                Value::List(list) => list.clone(),
                _ => return Err(EvalError::msg("pushできるのはリストです")),
            };
            let item = builtin_arg(name, &args, 1)?.clone();
            // 💡 Go版同様に元のリストは変えず、新しいリストを返す
            let mut out = list.borrow().clone();
            out.push(item);
            return Ok(Value::List(Rc::new(RefCell::new(out))));
        }
        "uniCheckType" => {
            if args.len() >= 2 {
                let want = stringify(&args[1]);
                let allowed = if args.len() >= 3 {
                    stringify(&args[2])
                } else {
                    String::new()
                };
                let (base, _) = crate::typecheck::type_base_args(
                    &crate::typecheck::normalize_type(&want),
                );
                match base.as_str() {
                    "" | "unknown" | "any" | "int" | "float" | "string" | "bool" | "null"
                    | "void" | "list" | "dict" => {}
                    _ => {
                        if allowed.is_empty() {
                            return Ok(args[0].clone());
                        }
                    }
                }
                crate::runtimecheck::check_value_type(
                    &args[0],
                    &want,
                    &classes_map(env),
                    &HashSet::new(),
                )?;
                return Ok(args[0].clone());
            }
        }
        _ => {}
    }
    if let Some(cls) = lookup_class(env, name) {
        let inst = Rc::new(Instance::new(cls.clone()));
        let init = find_method_def(env, &cls, "init");
        if let Some((method, defining)) = &init {
            check_private(env, defining, &method.visibility, "init")?;
        }
        // 💡 宣言フィールドは継承チェーン全体分を init 本体より前に初期化する
        init_instance_fields(env, &inst)?;
        let mut param_types: Vec<String> = Vec::new();
        if let Some((method, _)) = &init {
            if args.len() != method.params.len() {
                return Err(EvalError::msg(format!(
                    "{} の引数が {} 件ですが、{} 件渡されています",
                    cls.name,
                    method.params.len(),
                    args.len()
                )));
            }
            param_types = method.param_types.clone();
        } else if !args.is_empty() {
            return Err(EvalError::msg(format!(
                "クラス {} には init がありません",
                name
            )));
        }
        let classes = classes_map(env);
        let caller_bindings = env.borrow().type_bindings.clone();
        let bindings = crate::runtimecheck::resolve_bindings(
            &cls.name,
            &cls.type_params,
            type_args,
            &param_types,
            &args,
            &caller_bindings,
            &classes,
        )?;
        crate::runtimecheck::check_call_values(
            &cls.type_params,
            type_args,
            &param_types,
            &args,
            &bindings,
            &classes,
        )?;
        {
            let mut inst_args = inst.type_args.borrow_mut();
            for tp in &cls.type_params {
                inst_args.push(bindings.get(tp).cloned().unwrap_or_default());
            }
        }
        if init.is_some() {
            call_method(env, &inst, "init", args, &[])?;
        }
        return Ok(Value::Instance(inst));
    }
    let decl = match lookup_fn(env, name) {
        Some(decl) => decl,
        None => return Err(EvalError::msg(format!("未定義の関数: {}", name))),
    };
    if args.len() != decl.params.len() {
        return Err(EvalError::msg(format!(
            "{} の引数が {} 件ですが、{} 件渡されています",
            decl.name,
            decl.params.len(),
            args.len()
        )));
    }
    let has_pt = has_annot(&decl.param_types);
    let bindings = if !decl.type_params.is_empty() || !type_args.is_empty() || has_pt {
        let classes = classes_map(env);
        let caller_bindings = env.borrow().type_bindings.clone();
        let bindings = crate::runtimecheck::resolve_bindings(
            &decl.name,
            &decl.type_params,
            type_args,
            &decl.param_types,
            &args,
            &caller_bindings,
            &classes,
        )?;
        // 💡 引数検査は呼び出し時点（async でもタスク生成前）に行う
        crate::runtimecheck::check_call_values(
            &decl.type_params,
            type_args,
            &decl.param_types,
            &args,
            &bindings,
            &classes,
        )?;
        bindings
    } else {
        HashMap::new()
    };
    if decl.async_ {
        let caller = env.clone();
        Ok(Value::Task(Rc::new(Task::from_internal(move || {
            run_fn_body(&caller, &decl, args, bindings, has_pt)
        }))))
    } else {
        run_fn_body(env, &decl, args, bindings, has_pt)
    }
}

fn run_fn_body(
    caller: &EnvRef,
    decl: &Rc<FnDecl>,
    args: Vec<Value>,
    bindings: HashMap<String, String>,
    has_pt: bool,
) -> EvalResult<Value> {
        let child = child_env(caller);
        if !decl.defining_class.is_empty() {
            let cls = caller
                .borrow()
                .classes
                .borrow()
                .get(&decl.defining_class)
                .cloned();
            child.borrow_mut().caller_class = cls;
        }
        {
            let mut c = child.borrow_mut();
            if !decl.return_type.is_empty() {
                c.return_type = crate::typecheck::subst_type(&decl.return_type, &bindings);
            }
            for (i, (param, arg)) in decl.params.iter().zip(args.into_iter()).enumerate() {
                let owned = param.clone();
                if !c.vars.contains_key(&owned) {
                    c.order.push(owned.clone());
                }
                c.vars.insert(owned.clone(), arg);
                if has_pt && i < decl.param_types.len() && !decl.param_types[i].is_empty() {
                    let want = crate::typecheck::subst_type(&decl.param_types[i], &bindings);
                    c.var_types.insert(owned.clone(), want.clone());
                    c.known_types.insert(owned, want);
                } else if !has_pt && i < decl.type_params.len() {
                    if let Some(bound) = bindings.get(&decl.type_params[i]) {
                        if !bound.is_empty() {
                            c.known_types.insert(owned, bound.clone());
                        }
                    }
                }
            }
            if !bindings.is_empty() {
                c.type_bindings = bindings;
            }
        }
        match exec(&child, &decl.body)? {
            Flow::Return(v) => Ok(v),
            Flow::Throw(v) => Err(EvalError::Thrown(v)),
            _ => {
                let v = Value::Null;
                let return_type = child.borrow().return_type.clone();
                if !return_type.is_empty() {
                    check_resolved(&child, &v, &return_type)?;
                }
                Ok(v)
            }
        }
}

// 💡 lookup_class は環境の連なりからクラス定義を探す
fn lookup_class(env: &EnvRef, name: &str) -> Option<Rc<ClassDecl>> {
    let mut cur = env.clone();
    loop {
        let (found, parent) = {
            let e = cur.borrow();
            let found = e.classes.borrow().get(name).cloned();
            (found, e.parent.clone())
        };
        if found.is_some() {
            return found;
        }
        match parent {
            Some(parent) => cur = parent,
            None => return None,
        }
    }
}

// 💡 lookup_fn は環境の連なりから関数定義を探す
fn lookup_fn(env: &EnvRef, name: &str) -> Option<Rc<FnDecl>> {
    let mut cur = env.clone();
    loop {
        let (found, parent) = {
            let e = cur.borrow();
            let found = e.fns.borrow().get(name).cloned();
            (found, e.parent.clone())
        };
        if found.is_some() {
            return found;
        }
        match parent {
            Some(parent) => cur = parent,
            None => return None,
        }
    }
}

// 💡 parent_class は第一親クラス定義を返す（superの解決先）
fn parent_class(env: &EnvRef, cls: &ClassDecl) -> Option<Rc<ClassDecl>> {
    let names = cls.parent_names();
    match names.first() {
        Some(name) => lookup_class(env, name),
        None => None,
    }
}

// 💡 class_chain は多重継承の線形化を返す（自クラス→各親を左から深さ優先、同名は初出のみ）
fn class_chain(env: &EnvRef, cls: &Rc<ClassDecl>) -> Vec<Rc<ClassDecl>> {
    fn walk(
        env: &EnvRef,
        cls: &Rc<ClassDecl>,
        seen: &mut Vec<String>,
        out: &mut Vec<Rc<ClassDecl>>,
    ) {
        if seen.contains(&cls.name) {
            return;
        }
        seen.push(cls.name.clone());
        out.push(cls.clone());
        for name in cls.parent_names() {
            if let Some(parent) = lookup_class(env, &name) {
                walk(env, &parent, seen, out);
            }
        }
    }
    let mut seen = Vec::new();
    let mut out = Vec::new();
    walk(env, cls, &mut seen, &mut out);
    out
}

// 💡 class_ref は式が「変数で上書きされていないクラス名」ならそのクラスを返す
fn class_ref(env: &EnvRef, node: &Node) -> Option<Rc<ClassDecl>> {
    match node {
        Node::Ident(name) => {
            if name == "this" || name == "super" {
                return None;
            }
            if env_get(env, name).is_some() {
                return None;
            }
            lookup_class(env, name)
        }
        _ => None,
    }
}

// 💡 check_private はprivateメンバーへのクラス外アクセスを明示エラーにする
fn check_private(
    env: &EnvRef,
    defining: &ClassDecl,
    visibility: &str,
    name: &str,
) -> EvalResult<()> {
    if visibility != "private" {
        return Ok(());
    }
    let caller = env.borrow().caller_class.clone();
    if let Some(caller) = caller {
        if caller.name == defining.name {
            return Ok(());
        }
    }
    Err(EvalError::msg(format!(
        "private メンバー {}.{} へはクラス外からアクセスできません",
        defining.name, name
    )))
}

// 💡 find_instance_field はインスタンスフィールドと定義クラスを線形化順に探す
fn find_instance_field(
    env: &EnvRef,
    cls: &Rc<ClassDecl>,
    name: &str,
) -> Option<(Rc<InstanceField>, Rc<ClassDecl>)> {
    for c in class_chain(env, cls) {
        for f in &c.fields {
            if f.name == name {
                return Some((f.clone(), c.clone()));
            }
        }
    }
    None
}

// 💡 field_init_order はフィールド初期化順（親を左から再帰的に先に、次に自クラス）
fn field_init_order(env: &EnvRef, cls: &Rc<ClassDecl>) -> Vec<Rc<ClassDecl>> {
    fn walk(
        env: &EnvRef,
        c: &Rc<ClassDecl>,
        seen: &mut std::collections::HashSet<String>,
        out: &mut Vec<Rc<ClassDecl>>,
    ) {
        if !seen.insert(c.name.clone()) {
            return;
        }
        for name in c.parent_names() {
            if let Some(parent) = lookup_class(env, &name) {
                walk(env, &parent, seen, out);
            }
        }
        out.push(c.clone());
    }
    let mut out = Vec::new();
    let mut seen = std::collections::HashSet::new();
    walk(env, cls, &mut seen, &mut out);
    out
}

// 💡 init_instance_fields は宣言フィールドの初期化子を評価してインスタンスへ入れる
fn init_instance_fields(env: &EnvRef, inst: &Rc<Instance>) -> EvalResult<()> {
    for defining in field_init_order(env, &inst.class) {
        for field in &defining.fields {
            let v = match &field.val {
                Some(val) => {
                    let child = child_env(env);
                    child.borrow_mut().caller_class = Some(defining.clone());
                    env_set(&child, "this", Value::Instance(inst.clone()));
                    env_set(
                        &child,
                        "super",
                        Value::Super(Rc::new(SuperRef {
                            inst: inst.clone(),
                            class: defining.clone(),
                        })),
                    );
                    eval(&child, val)?
                }
                None => Value::Null,
            };
            if field.is_private() {
                inst.privates
                    .borrow_mut()
                    .insert(format!("{}.{}", defining.name, field.name), v);
            } else {
                inst.fields.borrow_mut().set(field.name.clone(), v);
            }
        }
    }
    Ok(())
}

// 💡 find_static_field は静的フィールドと定義クラスを線形化順に探す
fn find_static_field(
    env: &EnvRef,
    cls: &Rc<ClassDecl>,
    name: &str,
) -> Option<(Rc<StaticField>, Rc<ClassDecl>)> {
    for c in class_chain(env, cls) {
        for f in &c.static_fields {
            if f.name == name {
                return Some((f.clone(), c.clone()));
            }
        }
    }
    None
}

// 💡 init_statics はクラス定義時に静的フィールド初期化子を評価する（再定義時は作り直す）
fn init_statics(env: &EnvRef, cls: &Rc<ClassDecl>) -> EvalResult<()> {
    let store = Rc::new(RefCell::new(OrderedMap::new()));
    let statics = env.borrow().statics.clone();
    statics.borrow_mut().insert(cls.name.clone(), store.clone());
    let child = child_env(env);
    child.borrow_mut().caller_class = Some(cls.clone());
    for field in &cls.static_fields {
        if store.borrow().vals.contains_key(&field.name) {
            return Err(EvalError::msg(format!(
                "静的フィールド {}.{} が重複しています",
                cls.name, field.name
            )));
        }
        let v = match &field.val {
            Some(val) => eval(&child, val)?,
            None => Value::Null,
        };
        if !field.type_.is_empty() {
            check_resolved(&child, &v, &crate::typecheck::normalize_type(&field.type_))?;
        }
        store.borrow_mut().set(field.name.clone(), v);
    }
    Ok(())
}

fn static_store(env: &EnvRef, defining: &ClassDecl) -> Rc<RefCell<OrderedMap>> {
    let statics = env.borrow().statics.clone();
    if let Some(store) = statics.borrow().get(&defining.name) {
        return store.clone();
    }
    let store = Rc::new(RefCell::new(OrderedMap::new()));
    statics
        .borrow_mut()
        .insert(defining.name.clone(), store.clone());
    store
}

// 💡 get_static_field は ClassName.field 参照（継承した静的フィールドは定義側の値を共有）
fn get_static_field(env: &EnvRef, cls: &Rc<ClassDecl>, name: &str) -> EvalResult<Value> {
    let (field, defining) = match find_static_field(env, cls, name) {
        Some(found) => found,
        None => {
            if let Some((method, method_defining)) = find_method_def(env, cls, name) {
                if method.static_ {
                    return Err(EvalError::msg(format!(
                        "静的メソッド {}.{} は {}.{}(...) と呼び出してください",
                        method_defining.name, name, cls.name, name
                    )));
                }
                return Err(EvalError::msg(format!(
                    "インスタンスメソッド {}.{} へはインスタンス経由でアクセスしてください",
                    cls.name, name
                )));
            }
            return Err(EvalError::msg(format!(
                "未定義の静的フィールド: {}.{}",
                cls.name, name
            )));
        }
    };
    check_private(env, &defining, &field.visibility, name)?;
    let store = static_store(env, &defining);
    let value = store.borrow().get_cloned(name).unwrap_or(Value::Null);
    Ok(value)
}

// 💡 set_static_field は ClassName.field = ... 代入
fn set_static_field(env: &EnvRef, cls: &Rc<ClassDecl>, name: &str, val: Value) -> EvalResult<()> {
    let (field, defining) = match find_static_field(env, cls, name) {
        Some(found) => found,
        None => {
            return Err(EvalError::msg(format!(
                "未定義の静的フィールド: {}.{}（static let で宣言してください）",
                cls.name, name
            )))
        }
    };
    check_private(env, &defining, &field.visibility, name)?;
    if !field.type_.is_empty() {
        check_resolved(env, &val, &crate::typecheck::normalize_type(&field.type_))?;
    }
    static_store(env, &defining)
        .borrow_mut()
        .set(name.to_string(), val);
    Ok(())
}

// 💡 find_method_def は線形化順にメソッドと定義クラスを探す
fn find_method_def(
    env: &EnvRef,
    cls: &Rc<ClassDecl>,
    name: &str,
) -> Option<(Rc<FnDecl>, Rc<ClassDecl>)> {
    for c in class_chain(env, cls) {
        for m in &c.methods {
            if m.name == name {
                return Some((m.clone(), c.clone()));
            }
        }
    }
    None
}

fn call_method(
    env: &EnvRef,
    inst: &Rc<Instance>,
    name: &str,
    args: Vec<Value>,
    type_args: &[String],
) -> EvalResult<Value> {
    let start = inst.class.clone();
    call_method_from(env, inst, &start, name, args, type_args)
}

// 💡 method_bindings はクラス束縛とメソッド型引数・実引数から束縛を決め、
// 引数を検査する（呼び出し時点、async でもタスク生成前）。
fn method_bindings(
    env: &EnvRef,
    inst: Option<&Rc<Instance>>,
    defining: &Rc<ClassDecl>,
    method: &Rc<FnDecl>,
    args: &[Value],
    type_args: &[String],
) -> EvalResult<HashMap<String, String>> {
    if args.len() != method.params.len() {
        return Err(EvalError::msg(format!(
            "{}.{} の引数が {} 件ですが、{} 件渡されています",
            defining.name,
            method.name,
            method.params.len(),
            args.len()
        )));
    }
    let classes = classes_map(env);
    let mut bindings: HashMap<String, String> = HashMap::new();
    if let Some(inst) = inst {
        if let Some(class_bindings) =
            crate::runtimecheck::class_bindings_for(inst, &defining.name, &classes)
        {
            for (k, v) in class_bindings {
                bindings.insert(k, v);
            }
        }
    }
    let caller_bindings = env.borrow().type_bindings.clone();
    let method_bindings = crate::runtimecheck::resolve_bindings(
        &format!("{}.{}", defining.name, method.name),
        &method.type_params,
        type_args,
        &method.param_types,
        args,
        &caller_bindings,
        &classes,
    )?;
    for (k, v) in method_bindings {
        bindings.insert(k, v);
    }
    // 💡 注釈中のクラス型パラメータも束縛で解決して検査する
    let param_types: Vec<String> = method
        .param_types
        .iter()
        .map(|pt| crate::typecheck::subst_type(pt, &bindings))
        .collect();
    crate::runtimecheck::check_call_values(
        &method.type_params,
        type_args,
        &param_types,
        args,
        &bindings,
        &classes,
    )?;
    Ok(bindings)
}

// 💡 make_super はsuper参照値を作る（静的文脈では印付きダミーインスタンスを使う）
fn make_super(inst: Option<&Rc<Instance>>, defining: &Rc<ClassDecl>) -> Value {
    let inst = match inst {
        Some(inst) => inst.clone(),
        None => {
            let dummy = Instance::new(defining.clone());
            dummy
                .fields
                .borrow_mut()
                .set(STATIC_SUPER_MARKER.to_string(), Value::Bool(true));
            Rc::new(dummy)
        }
    };
    Value::Super(Rc::new(SuperRef {
        inst,
        class: defining.clone(),
    }))
}

fn is_static_super(sup: &SuperRef) -> bool {
    sup.inst
        .fields
        .borrow()
        .vals
        .contains_key(STATIC_SUPER_MARKER)
}

// 💡 run_method_body はメソッド本体を実行する（this/super/caller_classを設定）
fn run_method_body(
    env: &EnvRef,
    inst: Option<Rc<Instance>>,
    defining: &Rc<ClassDecl>,
    method: &Rc<FnDecl>,
    args: Vec<Value>,
    bindings: HashMap<String, String>,
) -> EvalResult<Value> {
    let caller = env.clone();
    let defining = defining.clone();
    let method = method.clone();
    let is_async = method.async_;
    let run = move || -> EvalResult<Value> {
        let child = child_env(&caller);
        child.borrow_mut().caller_class = Some(defining.clone());
        child.borrow_mut().type_bindings = bindings.clone();
        if !method.return_type.is_empty() && method.name != "init" {
            child.borrow_mut().return_type =
                crate::typecheck::subst_type(&method.return_type, &bindings);
        }
        if let Some(inst) = &inst {
            env_set(&child, "this", Value::Instance(inst.clone()));
            child.borrow_mut().known_types.insert(
                "this".to_string(),
                crate::runtimecheck::infer_type_from_value(&Value::Instance(inst.clone())),
            );
        }
        env_set(&child, "super", make_super(inst.as_ref(), &defining));
        for (i, param) in method.params.iter().enumerate() {
            env_set(&child, param, args[i].clone());
            if i < method.param_types.len() && !method.param_types[i].is_empty() {
                let want = crate::typecheck::subst_type(&method.param_types[i], &bindings);
                child.borrow_mut().var_types.insert(param.clone(), want.clone());
                child.borrow_mut().known_types.insert(param.clone(), want);
            } else if !has_annot(&method.param_types) && i < method.type_params.len() {
                if let Some(bound) = bindings.get(&method.type_params[i]) {
                    if !bound.is_empty() {
                        child
                            .borrow_mut()
                            .known_types
                            .insert(param.clone(), bound.clone());
                    }
                }
            }
        }
        match exec(&child, &method.body)? {
            Flow::Return(v) => Ok(v),
            Flow::Throw(v) => Err(EvalError::Thrown(v)),
            _ => {
                let v = Value::Null;
                let return_type = child.borrow().return_type.clone();
                if !return_type.is_empty() {
                    check_resolved(&child, &v, &return_type)?;
                }
                Ok(v)
            }
        }
    };
    if is_async {
        Ok(Value::Task(Rc::new(Task::from_internal(run))))
    } else {
        run()
    }
}

fn call_method_from(
    env: &EnvRef,
    inst: &Rc<Instance>,
    start: &Rc<ClassDecl>,
    name: &str,
    args: Vec<Value>,
    type_args: &[String],
) -> EvalResult<Value> {
    let (method, defining) = match find_method_def(env, start, name) {
        Some(found) => found,
        None => {
            return Err(EvalError::msg(format!(
                "未定義のメソッド: {}.{}",
                start.name, name
            )))
        }
    };
    if method.static_ {
        return Err(EvalError::msg(format!(
            "静的メソッド {}.{} は {}.{}(...) と呼び出してください",
            defining.name, name, defining.name, name
        )));
    }
    check_private(env, &defining, &method.visibility, name)?;
    let bindings = method_bindings(env, Some(inst), &defining, &method, &args, type_args)?;
    run_method_body(env, Some(inst.clone()), &defining, &method, args, bindings)
}

// 💡 call_static は ClassName.method() 呼び出し
fn call_static(
    env: &EnvRef,
    cls: &Rc<ClassDecl>,
    name: &str,
    args: Vec<Value>,
    type_args: &[String],
) -> EvalResult<Value> {
    call_static_from(env, cls, name, args, type_args)
}

fn call_static_from(
    env: &EnvRef,
    start: &Rc<ClassDecl>,
    name: &str,
    args: Vec<Value>,
    type_args: &[String],
) -> EvalResult<Value> {
    let (method, defining) = match find_method_def(env, start, name) {
        Some(found) => found,
        None => {
            if find_static_field(env, start, name).is_some() {
                return Err(EvalError::msg(format!(
                    "静的フィールド {}.{} は呼び出せません",
                    start.name, name
                )));
            }
            return Err(EvalError::msg(format!(
                "未定義の静的メソッド: {}.{}",
                start.name, name
            )));
        }
    };
    if !method.static_ {
        return Err(EvalError::msg(format!(
            "インスタンスメソッド {}.{} へはインスタンス経由でアクセスしてください",
            defining.name, name
        )));
    }
    check_private(env, &defining, &method.visibility, name)?;
    let bindings = method_bindings(env, None, &defining, &method, &args, type_args)?;
    run_method_body(env, None, &defining, &method, args, bindings)
}

// 📌 プログラム実行（出力・環境・エラー文字列を返す）
pub fn run_program(prog: &Program) -> (String, Env, Option<String>) {
    let (transformed, info) = match crate::transform::transform_program(prog) {
        Ok(pair) => pair,
        Err(e) => {
            let env = Env::new();
            return (String::new(), env, Some(e));
        }
    };
    let env: EnvRef = Rc::new(RefCell::new(Env::new()));
    let error = match exec(&env, &transformed.stmts) {
        Ok(Flow::Throw(v)) => Some(format!("未捕捉の例外: {}", stringify(&v))),
        Ok(_) => None,
        Err(e) => Some(e.to_string()),
    };
    let out = env.borrow().out.borrow().clone();
    // 💡 形式変換へ箱・一時変数・ラムダ内部表現を漏らさない
    {
        let mut e = env.borrow_mut();
        for name in &info.temp_names {
            e.vars.remove(name);
        }
        for name in &info.boxed_top {
            if let Some(Value::Map(map)) = e.vars.get(name).cloned() {
                let v = map
                    .borrow()
                    .get_cloned(crate::transform::BOX_KEY)
                    .unwrap_or(Value::Null);
                e.vars.insert(name.clone(), v);
            }
        }
        let mut order: Vec<String> = Vec::new();
        for name in e.order.clone() {
            if let Some(v) = e.vars.get(&name).cloned() {
                e.vars.insert(name.clone(), sanitize_env_value(&v));
                order.push(name);
            }
        }
        e.order = order;
    }
    let env = env.borrow().clone();
    (out, env, error)
}

// 💡 sanitize_env_value はラムダ辞書を表示用文字列へ置き換えた複製を返す
fn sanitize_env_value(v: &Value) -> Value {
    match v {
        Value::Map(map) => {
            let map = map.borrow();
            if map.vals.contains_key(crate::transform::LAMBDA_KEY)
                && map.vals.contains_key(crate::transform::ENV_KEY)
            {
                return Value::Str("<lambda>".to_string());
            }
            let mut out = OrderedMap::new();
            out.keys = map.keys.clone();
            for k in &map.keys {
                let val = map.vals.get(k).cloned().unwrap_or(Value::Null);
                out.vals.insert(k.clone(), sanitize_env_value(&val));
            }
            Value::Map(Rc::new(RefCell::new(out)))
        }
        Value::List(list) => Value::List(Rc::new(RefCell::new(
            list.borrow().iter().map(sanitize_env_value).collect(),
        ))),
        Value::Instance(inst) => {
            let cp = Rc::new(Instance {
                class: inst.class.clone(),
                fields: Rc::new(RefCell::new(OrderedMap::new())),
                privates: inst.privates.clone(),
                type_args: RefCell::new(inst.type_args.borrow().clone()),
            });
            if let Value::Map(fields) =
                sanitize_env_value(&Value::Map(inst.fields.clone()))
            {
                *cp.fields.borrow_mut() = fields.borrow().clone();
            }
            Value::Instance(cp)
        }
        _ => v.clone(),
    }
}
