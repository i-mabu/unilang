using System;
using System.Collections.Generic;
class Program {
    static string S(object v) {
        if (v == null) return "null";
        if (v is double) { double d = (double)v; return d == Math.Floor(d) ? ((long)d).ToString() : d.ToString(); }
        if (v is bool) return ((bool)v) ? "true" : "false";
        if (v is List<object>) { var p = new List<string>(); foreach (var e in (List<object>)v) p.Add(S(e)); return "[" + string.Join(", ", p) + "]"; }
        if (v is Dictionary<string, object>) { var p = new List<string>(); foreach (var kv in (Dictionary<string, object>)v) { if (!kv.Key.StartsWith("_uni_priv_")) p.Add(kv.Key + ": " + S(kv.Value)); } return "{" + string.Join(", ", p) + "}"; }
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
static object total(object xs) {
    object sum = 0.0;
    foreach (object x in ListOf(xs)) {
        sum = Add(sum, x);
    }
    return sum;
}
static void Main() {
    object name = "UniLang";
    object scores = ListLit(80.0, 90.0, 100.0);
    Print(Add("Hello, ", name));
    Print(total(scores));
    Print(Len(scores));
    if (Truthy(Ge(total(scores), 270.0))) {
        Print("excellent");
    } else {
        Print("keep going");
    }
    object i = 0.0;
    while (Truthy(Lt(i, 3.0))) {
        Print(i);
        i = Add(i, 1.0);
    }
}
}
