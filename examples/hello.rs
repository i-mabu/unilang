#[derive(Clone, Debug)]
enum V { Null, Bool(bool), Num(f64), Str(String), List(std::rc::Rc<std::cell::RefCell<Vec<V>>>), Dict(std::rc::Rc<std::cell::RefCell<std::collections::BTreeMap<String, V>>>) }
fn s(v: &V) -> String {
    match v {
        V::Null => "null".to_string(),
        V::Bool(b) => b.to_string(),
        V::Num(n) => if n.fract() == 0.0 { format!("{}", *n as i64) } else { format!("{}", n) },
        V::Str(x) => x.clone(),
        V::List(xs) => format!("[{}]", xs.borrow().iter().map(|e| s(e)).collect::<Vec<_>>().join(", ")),
        V::Dict(m) => format!("{{{}}}", m.borrow().iter().filter(|(k, _)| !k.starts_with("_uni_priv_")).map(|(k, e)| format!("{}: {}", k, s(e))).collect::<Vec<_>>().join(", ")),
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

fn total(xs: V) -> V {
    let mut sum: V = V::Num(0.0);
    for x in list(xs.clone()) {
        sum = add(sum.clone(), x.clone());
    }
    return sum.clone();
}
fn main() {
    std::panic::set_hook(Box::new(|_| {}));
    let mut name: V = V::Str("UniLang".to_string());
    let mut scores: V = V::List(std::rc::Rc::new(std::cell::RefCell::new(vec![V::Num(80.0), V::Num(90.0), V::Num(100.0)])));
    printv(vec![add(V::Str("Hello, ".to_string()), name.clone())]);
    printv(vec![total(scores.clone())]);
    printv(vec![lenv(scores.clone())]);
    if truthy(&ge(total(scores.clone()), V::Num(270.0))) {
        printv(vec![V::Str("excellent".to_string())]);
    } else {
        printv(vec![V::Str("keep going".to_string())]);
    }
    let mut i: V = V::Num(0.0);
    while truthy(&lt(i.clone(), V::Num(3.0))) {
        printv(vec![i.clone()]);
        i = add(i.clone(), V::Num(1.0));
    }
}
