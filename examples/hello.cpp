#include <cmath>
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

V total(V xs);

V total(V xs) {
    V sum = vnum(0.0);
    for (auto _item1 : uniList(xs)) {
        V x = _item1;
        sum = uniAdd(sum, x);
    }
    return sum;
}
int main() {
    V name = vstr("UniLang");
    V scores = vlist({vnum(80.0), vnum(90.0), vnum(100.0)});
    uniPrint({uniAdd(vstr("Hello, "), name)});
    uniPrint({total(scores)});
    uniPrint({uniLen(scores)});
    if (uniTruthy(uniGe(total(scores), vnum(270.0)))) {
        uniPrint({vstr("excellent")});
    } else {
        uniPrint({vstr("keep going")});
    }
    V i = vnum(0.0);
    while (uniTruthy(uniLt(i, vnum(3.0)))) {
        uniPrint({i});
        i = uniAdd(i, vnum(1.0));
    }
    return 0;
}
