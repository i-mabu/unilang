// 📌 Kotlin/Swift/C/C++ 生成コード用ランタイム

// 💡 Kotlin 用ランタイム（Go版プレリュードそのまま）
pub const KOTLIN_PRELUDE: &str = r#"fun uniStr(v: Any?): String {
    return when (v) {
        null -> "null"
        is Boolean -> v.toString()
        is Double -> if (v == Math.floor(v)) v.toLong().toString() else v.toString()
        is String -> v
        is List<*> -> "[" + v.joinToString(", ") { uniStr(it) } + "]"
        is Map<*, *> -> if (v.containsKey("__uni_lambda") && v.containsKey("__uni_env")) "<lambda>" else "{" + v.entries.filter { !it.key.toString().startsWith("_uni_priv_") }.joinToString(", ") { it.key.toString() + ": " + uniStr(it.value) } + "}"
        else -> v.toString()
    }
}
fun uniNum(v: Any?): Double = when (v) {
    is Double -> v
    is Number -> v.toDouble()
    is String -> v.toDoubleOrNull() ?: 0.0
    else -> 0.0
}
fun uniTruthy(v: Any?): Boolean = when (v) {
    null -> false
    is Boolean -> v
    is Double -> v != 0.0
    is String -> v.isNotEmpty()
    else -> true
}
fun uniPrint(vararg args: Any?): Any? { println(args.joinToString(" ") { uniStr(it) }); return null }
fun uniAdd(a: Any?, b: Any?): Any? = if (a is String || b is String) uniStr(a) + uniStr(b) else uniNum(a) + uniNum(b)
fun uniSub(a: Any?, b: Any?): Any? = uniNum(a) - uniNum(b)
fun uniMul(a: Any?, b: Any?): Any? = uniNum(a) * uniNum(b)
fun uniDiv(a: Any?, b: Any?): Any? = uniNum(a) / uniNum(b)
fun uniMod(a: Any?, b: Any?): Any? = uniNum(a) % uniNum(b)
fun uniNeg(a: Any?): Any? = -uniNum(a)
fun uniEq(a: Any?, b: Any?): Any? = uniStr(a) == uniStr(b)
fun uniNe(a: Any?, b: Any?): Any? = uniStr(a) != uniStr(b)
fun uniLt(a: Any?, b: Any?): Any? = uniNum(a) < uniNum(b)
fun uniLe(a: Any?, b: Any?): Any? = uniNum(a) <= uniNum(b)
fun uniGt(a: Any?, b: Any?): Any? = uniNum(a) > uniNum(b)
fun uniGe(a: Any?, b: Any?): Any? = uniNum(a) >= uniNum(b)
fun uniLen(a: Any?): Any? = when (a) {
    is List<*> -> a.size.toDouble()
    is String -> a.length.toDouble()
    is Map<*, *> -> a.size.toDouble()
    else -> 0.0
}
fun uniRange(a: Any?): Any? = (0 until uniNum(a).toInt()).map { it.toDouble() }.toMutableList()
fun uniList(a: Any?): MutableList<Any?> = if (a is MutableList<*>) @Suppress("UNCHECKED_CAST") (a as MutableList<Any?>) else mutableListOf()
fun uniGet(a: Any?, idx: Any?): Any? = when (a) {
    is List<*> -> a[uniNum(idx).toInt()]
    is String -> a[uniNum(idx).toInt()].toString()
    is Map<*, *> -> a[uniStr(idx)]
    else -> null
}
fun uniSet(a: Any?, idx: Any?, v: Any?) {
    when (a) {
        is MutableList<*> -> @Suppress("UNCHECKED_CAST") (a as MutableList<Any?>)[uniNum(idx).toInt()] = v
        is MutableMap<*, *> -> @Suppress("UNCHECKED_CAST") (a as MutableMap<String, Any?>)[uniStr(idx)] = v
    }
}
fun uniStrV(a: Any?): Any? = uniStr(a)
fun uniInt(a: Any?): Any? = Math.floor(uniNum(a))
fun uniPush(a: Any?, b: Any?): Any? { val o = uniList(a).toMutableList(); o.add(b); return o }

"#;

// 💡 Swift 用ランタイム（Go版プレリュードそのまま）
pub const SWIFT_PRELUDE: &str = r#"import Foundation
typealias V = Any?
struct UniThrow: Error { var value: V }
final class UniList { var items: [V]; init(_ xs: [V]) { items = xs } }
final class UniDict { var map: [String: V]; init(_ m: [String: V]) { map = m } }
func uniStr(_ v: V) -> String {
    if v == nil { return "null" }
    if let b = v as? Bool { return b ? "true" : "false" }
    if let d = v as? Double { return d == floor(d) ? String(Int64(d)) : String(d) }
    if let s = v as? String { return s }
    if let xs = v as? UniList { return "[" + xs.items.map { uniStr($0) }.joined(separator: ", ") + "]" }
    if let m = v as? UniDict { if m.map["__uni_lambda"] != nil && m.map["__uni_env"] != nil { return "<lambda>" }; return "{" + m.map.keys.sorted().filter { !$0.hasPrefix("_uni_priv_") }.map { $0 + ": " + uniStr(m.map[$0] ?? nil) }.joined(separator: ", ") + "}" }
    return String(describing: v!)
}
func uniNum(_ v: V) -> Double {
    if let d = v as? Double { return d }
    if let s = v as? String { return Double(s) ?? 0 }
    return 0
}
func uniTruthy(_ v: V) -> Bool {
    if v == nil { return false }
    if let b = v as? Bool { return b }
    if let d = v as? Double { return d != 0 }
    if let s = v as? String { return !s.isEmpty }
    return true
}
func uniPrint(_ args: V...) -> V { print(args.map { uniStr($0) }.joined(separator: " ")); return nil }
func uniAdd(_ a: V, _ b: V) -> V { if a is String || b is String { return uniStr(a) + uniStr(b) }; return uniNum(a) + uniNum(b) }
func uniSub(_ a: V, _ b: V) -> V { return uniNum(a) - uniNum(b) }
func uniMul(_ a: V, _ b: V) -> V { return uniNum(a) * uniNum(b) }
func uniDiv(_ a: V, _ b: V) -> V { return uniNum(a) / uniNum(b) }
func uniMod(_ a: V, _ b: V) -> V { return uniNum(a).truncatingRemainder(dividingBy: uniNum(b)) }
func uniNeg(_ a: V) -> V { return -uniNum(a) }
func uniEq(_ a: V, _ b: V) -> V { return uniStr(a) == uniStr(b) }
func uniNe(_ a: V, _ b: V) -> V { return uniStr(a) != uniStr(b) }
func uniLt(_ a: V, _ b: V) -> V { return uniNum(a) < uniNum(b) }
func uniLe(_ a: V, _ b: V) -> V { return uniNum(a) <= uniNum(b) }
func uniGt(_ a: V, _ b: V) -> V { return uniNum(a) > uniNum(b) }
func uniGe(_ a: V, _ b: V) -> V { return uniNum(a) >= uniNum(b) }
func uniLen(_ a: V) -> V {
    if let xs = a as? UniList { return Double(xs.items.count) }
    if let s = a as? String { return Double(s.count) }
    if let m = a as? UniDict { return Double(m.map.count) }
    return 0.0
}
func uniRange(_ a: V) -> V { return UniList((0..<Int(uniNum(a))).map { Double($0) as V }) }
func uniList(_ a: V) -> [V] { return (a as? UniList)?.items ?? [] }
func uniGet(_ a: V, _ idx: V) -> V {
    if let xs = a as? UniList { return xs.items[Int(uniNum(idx))] }
    if let s = a as? String { return String(Array(s)[Int(uniNum(idx))]) }
    if let m = a as? UniDict { return m.map[uniStr(idx)] ?? nil }
    return nil
}
func uniSet(_ a: V, _ idx: V, _ v: V) {
    if let xs = a as? UniList { xs.items[Int(uniNum(idx))] = v; return }
    if let m = a as? UniDict { m.map[uniStr(idx)] = v; return }
}
func uniStrV(_ a: V) -> V { return uniStr(a) }
func uniInt(_ a: V) -> V { return floor(uniNum(a)) }
func uniPush(_ a: V, _ b: V) -> V { var o = uniList(a); o.append(b); return UniList(o) }

"#;

// 💡 C++ 用ランタイム（Go版プレリュードそのまま）
pub const CPP_PRELUDE: &str = r#"#include <cmath>
#include <cstdio>
#include <initializer_list>
#include <memory>
#include <string>
#include <utility>
#include <vector>
struct V {
    int t; double n; bool b; std::string s;
    std::shared_ptr<std::vector<V>> items;
    std::shared_ptr<std::vector<std::pair<std::string, V>>> map;
    V() : t(0), n(0), b(false) {}
};
static V vnull() { return V(); }
static V vbool(bool x) { V v; v.t = 1; v.b = x; return v; }
static V vnum(double x) { V v; v.t = 2; v.n = x; return v; }
static V vstr(const std::string& x) { V v; v.t = 3; v.s = x; return v; }
static V vlist(std::initializer_list<V> xs) { V v; v.t = 4; v.items = std::make_shared<std::vector<V>>(xs); return v; }
static V vdict(std::initializer_list<std::pair<std::string, V>> xs) { V v; v.t = 5; v.map = std::make_shared<std::vector<std::pair<std::string, V>>>(xs); return v; }
static std::string uniToStr(const V& v) {
    switch (v.t) {
        case 0: return "null";
        case 1: return v.b ? "true" : "false";
        case 2: {
            if (v.n == std::floor(v.n)) return std::to_string((long long)v.n);
            char buf[64]; std::snprintf(buf, sizeof(buf), "%g", v.n); return buf;
        }
        case 3: return v.s;
        case 4: {
            std::string o = "[";
            for (size_t i = 0; i < v.items->size(); i++) { if (i) o += ", "; o += uniToStr((*v.items)[i]); }
            return o + "]";
        }
        case 5: {
            bool hasLambda = false, hasEnv = false;
            for (auto& kv : *v.map) { if (kv.first == "__uni_lambda") hasLambda = true; if (kv.first == "__uni_env") hasEnv = true; }
            if (hasLambda && hasEnv) return "<lambda>";
            std::string o = "{";
            bool first = true; for (size_t i = 0; i < v.map->size(); i++) { if ((*v.map)[i].first.rfind("_uni_priv_", 0) == 0) continue; if (!first) o += ", "; first = false; o += (*v.map)[i].first + ": " + uniToStr((*v.map)[i].second); }
            return o + "}";
        }
    }
    return "";
}
static double uniNum(const V& v) { return v.t == 2 ? v.n : (v.t == 3 ? std::atof(v.s.c_str()) : 0); }
static bool uniTruthy(const V& v) {
    if (v.t == 0) return false;
    if (v.t == 1) return v.b;
    if (v.t == 2) return v.n != 0;
    if (v.t == 3) return !v.s.empty();
    return true;
}
static V uniPrint(std::initializer_list<V> args) {
    bool first = true;
    for (auto& a : args) { if (!first) std::printf(" "); first = false; std::printf("%s", uniToStr(a).c_str()); }
    std::printf("\n"); return vnull();
}
static V uniAdd(const V& a, const V& b) { if (a.t == 3 || b.t == 3) return vstr(uniToStr(a) + uniToStr(b)); return vnum(uniNum(a) + uniNum(b)); }
static V uniSub(const V& a, const V& b) { return vnum(uniNum(a) - uniNum(b)); }
static V uniMul(const V& a, const V& b) { return vnum(uniNum(a) * uniNum(b)); }
static V uniDiv(const V& a, const V& b) { return vnum(uniNum(a) / uniNum(b)); }
static V uniMod(const V& a, const V& b) { return vnum(std::fmod(uniNum(a), uniNum(b))); }
static V uniNeg(const V& a) { return vnum(-uniNum(a)); }
static V uniEq(const V& a, const V& b) { return vbool(uniToStr(a) == uniToStr(b)); }
static V uniNe(const V& a, const V& b) { return vbool(uniToStr(a) != uniToStr(b)); }
static V uniLt(const V& a, const V& b) { return vbool(uniNum(a) < uniNum(b)); }
static V uniLe(const V& a, const V& b) { return vbool(uniNum(a) <= uniNum(b)); }
static V uniGt(const V& a, const V& b) { return vbool(uniNum(a) > uniNum(b)); }
static V uniGe(const V& a, const V& b) { return vbool(uniNum(a) >= uniNum(b)); }
static V uniLen(const V& a) {
    if (a.t == 4) return vnum((double)a.items->size());
    if (a.t == 3) return vnum((double)a.s.size());
    if (a.t == 5) return vnum((double)a.map->size());
    return vnum(0);
}
static V uniRange(const V& a) { V v; v.t = 4; v.items = std::make_shared<std::vector<V>>(); for (int i = 0; i < (int)uniNum(a); i++) v.items->push_back(vnum(i)); return v; }
static std::vector<V> uniList(const V& a) { return a.t == 4 ? *a.items : std::vector<V>(); }
static V uniGet(const V& a, const V& idx) {
    if (a.t == 4) return (*a.items)[(size_t)uniNum(idx)];
    if (a.t == 3) return vstr(std::string(1, a.s[(size_t)uniNum(idx)]));
    if (a.t == 5) { for (auto& kv : *a.map) if (kv.first == uniToStr(idx)) return kv.second; }
    return vnull();
}
static void uniSet(const V& a, const V& idx, const V& v) {
    if (a.t == 4) { (*a.items)[(size_t)uniNum(idx)] = v; return; }
    if (a.t == 5) {
        for (auto& kv : *a.map) if (kv.first == uniToStr(idx)) { kv.second = v; return; }
        a.map->push_back({uniToStr(idx), v});
    }
}
static V uniStrV(const V& a) { return vstr(uniToStr(a)); }
static V uniInt(const V& a) { return vnum(std::floor(uniNum(a))); }
static V uniPush(const V& a, const V& b) { V v; v.t = 4; v.items = std::make_shared<std::vector<V>>(uniList(a)); v.items->push_back(b); return v; }

"#;

// 💡 C 用ランタイム（Go版プレリュードそのまま）
pub const C_PRELUDE: &str = r#"#define _POSIX_C_SOURCE 200809L
#include <math.h>
#include <setjmp.h>
#include <stdarg.h>
#include <stdbool.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
typedef struct V V;
typedef struct Impl {
    int t; double n; bool b; char* s;
    V* items; int len; int cap;
    char** keys; V* vals; int mlen; int mcap;
} Impl;
struct V { Impl* p; };
static V vmake(int t) { V v; v.p = (Impl*)calloc(1, sizeof(Impl)); v.p->t = t; return v; }
static V vnull(void) { return vmake(0); }
static V vbool(bool x) { V v = vmake(1); v.p->b = x; return v; }
static V vnum(double x) { V v = vmake(2); v.p->n = x; return v; }
static V vstr(const char* x) { V v = vmake(3); v.p->s = strdup(x); return v; }
static V vlist(int n, ...) {
    V v = vmake(4); v.p->cap = n > 8 ? n : 8; v.p->len = n;
    v.p->items = (V*)calloc(v.p->cap, sizeof(V));
    va_list ap; va_start(ap, n);
    for (int i = 0; i < n; i++) v.p->items[i] = va_arg(ap, V);
    va_end(ap); return v;
}
static V vdict(int n, ...) {
    V v = vmake(5); v.p->mcap = n > 8 ? n : 8; v.p->mlen = n;
    v.p->keys = (char**)calloc(v.p->mcap, sizeof(char*));
    v.p->vals = (V*)calloc(v.p->mcap, sizeof(V));
    va_list ap; va_start(ap, n);
    for (int i = 0; i < n; i++) { v.p->keys[i] = strdup(va_arg(ap, const char*)); v.p->vals[i] = va_arg(ap, V); }
    va_end(ap); return v;
}
static char* uniToStr(V v);
static char* uniJoin(V* xs, int n, const char* sep, int dict, char** keys) {
    size_t cap = 64, len = 0; char* o = (char*)malloc(cap); o[0] = 0;
    int emitted = 0;
    for (int i = 0; i < n; i++) {
        if (dict && strncmp(keys[i], "_uni_priv_", 10) == 0) continue;
        char* part = uniToStr(xs[i]);
        size_t need = len + strlen(part) + strlen(sep) + (dict ? strlen(keys[i]) + 2 : 0) + 1;
        while (need > cap) { cap *= 2; o = (char*)realloc(o, cap); }
        if (emitted) { strcat(o, sep); len += strlen(sep); }
        emitted++;
        if (dict) { strcat(o, keys[i]); strcat(o, ": "); len += strlen(keys[i]) + 2; }
        strcat(o, part); len += strlen(part); free(part);
    }
    return o;
}
static char* uniToStr(V v) {
    char buf[64];
    switch (v.p->t) {
        case 0: return strdup("null");
        case 1: return strdup(v.p->b ? "true" : "false");
        case 2:
            if (v.p->n == floor(v.p->n)) snprintf(buf, sizeof(buf), "%lld", (long long)v.p->n);
            else snprintf(buf, sizeof(buf), "%g", v.p->n);
            return strdup(buf);
        case 3: return strdup(v.p->s);
        case 4: { char* j = uniJoin(v.p->items, v.p->len, ", ", 0, NULL); char* o = (char*)malloc(strlen(j) + 3); sprintf(o, "[%s]", j); free(j); return o; }
        case 5: {
            int hasLambda = 0, hasEnv = 0;
            for (int i = 0; i < v.p->mlen; i++) { if (strcmp(v.p->keys[i], "__uni_lambda") == 0) hasLambda = 1; if (strcmp(v.p->keys[i], "__uni_env") == 0) hasEnv = 1; }
            if (hasLambda && hasEnv) return strdup("<lambda>");
            char* j = uniJoin(v.p->vals, v.p->mlen, ", ", 1, v.p->keys); char* o = (char*)malloc(strlen(j) + 3); sprintf(o, "{%s}", j); free(j); return o;
        }
    }
    return strdup("");
}
static double uniNum(V v) { return v.p->t == 2 ? v.p->n : (v.p->t == 3 ? atof(v.p->s) : 0); }
static bool uniTruthy(V v) {
    if (v.p->t == 0) return false;
    if (v.p->t == 1) return v.p->b;
    if (v.p->t == 2) return v.p->n != 0;
    if (v.p->t == 3) return v.p->s[0] != 0;
    return true;
}
static V uniPrint(int n, ...) {
    va_list ap; va_start(ap, n);
    for (int i = 0; i < n; i++) { if (i) printf(" "); char* s = uniToStr(va_arg(ap, V)); printf("%s", s); free(s); }
    va_end(ap); printf("\n"); return vnull();
}
static V uniAdd(V a, V b) {
    if (a.p->t == 3 || b.p->t == 3) {
        char* x = uniToStr(a); char* y = uniToStr(b);
        char* o = (char*)malloc(strlen(x) + strlen(y) + 1); strcpy(o, x); strcat(o, y);
        V v = vstr(o); free(x); free(y); free(o); return v;
    }
    return vnum(uniNum(a) + uniNum(b));
}
static V uniSub(V a, V b) { return vnum(uniNum(a) - uniNum(b)); }
static V uniMul(V a, V b) { return vnum(uniNum(a) * uniNum(b)); }
static V uniDiv(V a, V b) { return vnum(uniNum(a) / uniNum(b)); }
static V uniMod(V a, V b) { return vnum(fmod(uniNum(a), uniNum(b))); }
static V uniNeg(V a) { return vnum(-uniNum(a)); }
static V uniEq(V a, V b) { char* x = uniToStr(a); char* y = uniToStr(b); bool r = strcmp(x, y) == 0; free(x); free(y); return vbool(r); }
static V uniNe(V a, V b) { char* x = uniToStr(a); char* y = uniToStr(b); bool r = strcmp(x, y) != 0; free(x); free(y); return vbool(r); }
static V uniLt(V a, V b) { return vbool(uniNum(a) < uniNum(b)); }
static V uniLe(V a, V b) { return vbool(uniNum(a) <= uniNum(b)); }
static V uniGt(V a, V b) { return vbool(uniNum(a) > uniNum(b)); }
static V uniGe(V a, V b) { return vbool(uniNum(a) >= uniNum(b)); }
static V uniLen(V a) {
    if (a.p->t == 4) return vnum(a.p->len);
    if (a.p->t == 3) return vnum((double)strlen(a.p->s));
    if (a.p->t == 5) return vnum(a.p->mlen);
    return vnum(0);
}
static V uniRange(V a) {
    int n = (int)uniNum(a); V v = vmake(4);
    v.p->cap = n > 8 ? n : 8; v.p->len = n;
    v.p->items = (V*)calloc(v.p->cap, sizeof(V));
    for (int i = 0; i < n; i++) v.p->items[i] = vnum(i);
    return v;
}
static int uniListLen(V a) { return a.p->t == 4 ? a.p->len : 0; }
static V uniIndexNum(V a, int i) { return a.p->items[i]; }
static V uniGet(V a, V idx) {
    if (a.p->t == 4) return a.p->items[(int)uniNum(idx)];
    if (a.p->t == 3) { char buf[2] = {a.p->s[(int)uniNum(idx)], 0}; return vstr(buf); }
    if (a.p->t == 5) { char* k = uniToStr(idx); for (int i = 0; i < a.p->mlen; i++) if (strcmp(a.p->keys[i], k) == 0) { free(k); return a.p->vals[i]; } free(k); }
    return vnull();
}
static void uniSet(V a, V idx, V v) {
    if (a.p->t == 4) { a.p->items[(int)uniNum(idx)] = v; return; }
    if (a.p->t == 5) {
        char* k = uniToStr(idx);
        for (int i = 0; i < a.p->mlen; i++) if (strcmp(a.p->keys[i], k) == 0) { a.p->vals[i] = v; free(k); return; }
        if (a.p->mlen >= a.p->mcap) { a.p->mcap *= 2; a.p->keys = (char**)realloc(a.p->keys, a.p->mcap * sizeof(char*)); a.p->vals = (V*)realloc(a.p->vals, a.p->mcap * sizeof(V)); }
        a.p->keys[a.p->mlen] = k; a.p->vals[a.p->mlen] = v; a.p->mlen++;
    }
}
static V uniStrV(V a) { char* s = uniToStr(a); V v = vstr(s); free(s); return v; }
static V uniInt(V a) { return vnum(floor(uniNum(a))); }
static V uniPush(V a, V b) {
    V v = vmake(4); int n = uniListLen(a);
    v.p->cap = n + 8; v.p->len = n + 1;
    v.p->items = (V*)calloc(v.p->cap, sizeof(V));
    for (int i = 0; i < n; i++) v.p->items[i] = a.p->items[i];
    v.p->items[n] = b; return v;
}
static jmp_buf uniJmp[64];
static int uniJmpTop = 0;
static V uniThrown;
static void uniThrow(V v) {
    uniThrown = v;
    if (uniJmpTop <= 0) { char* s = uniToStr(v); printf("未捕捉の例外: %s\n", s); exit(1); }
    longjmp(uniJmp[--uniJmpTop], 1);
}

"#;
