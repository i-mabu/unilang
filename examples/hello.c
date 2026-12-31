#define _POSIX_C_SOURCE 200809L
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

static int uniTypeParts(const char* t, char* base, char args[][128], int maxArgs) {
    const char* lt = strchr(t, '<');
    if (!lt || t[strlen(t) - 1] != '>') {
        strncpy(base, t, 127); base[127] = 0;
        return 0;
    }
    size_t blen = (size_t)(lt - t);
    if (blen > 127) blen = 127;
    memcpy(base, t, blen); base[blen] = 0;
    const char* inner = lt + 1;
    size_t innerLen = strlen(inner) - 1;
    int depth = 0;
    int count = 0;
    size_t start = 0;
    for (size_t j = 0; j <= innerLen; j++) {
        char c = j < innerLen ? inner[j] : ',';
        if (c == '<') depth++;
        else if (c == '>') depth--;
        else if (c == ',' && depth == 0) {
            if (count < maxArgs) {
                size_t len = j - start;
                if (len > 127) len = 127;
                memcpy(args[count], inner + start, len);
                args[count][len] = 0;
                count++;
            }
            start = j + 1;
        }
    }
    return count;
}
static void uniActualType(V v, char* out, size_t cap) {
    switch (v.p->t) {
        case 0: snprintf(out, cap, "null"); return;
        case 1: snprintf(out, cap, "bool"); return;
        case 2: snprintf(out, cap, "%s", v.p->n == floor(v.p->n) ? "int" : "float"); return;
        case 3: snprintf(out, cap, "string"); return;
        case 4: snprintf(out, cap, "list"); return;
        case 5: {
            V cls = uniGet(v, vstr("__class"));
            if (cls.p->t == 3) {
                V tags = uniGet(v, vstr("__typeArgs"));
                if (tags.p->t == 4 && tags.p->len > 0) {
                    char joined[256] = "";
                    for (int i = 0; i < tags.p->len; i++) {
                        if (i) strcat(joined, ",");
                        char* part = uniToStr(tags.p->items[i]);
                        strcat(joined, part);
                        free(part);
                    }
                    snprintf(out, cap, "%s<%s>", cls.p->s, joined);
                } else {
                    snprintf(out, cap, "%s", cls.p->s);
                }
                return;
            }
            snprintf(out, cap, "dict");
            return;
        }
    }
    snprintf(out, cap, "unknown");
}
static int uniTypeNameCompatible(const char* want, const char* got) {
    if (strcmp(want, got) == 0) return 1;
    if (strcmp(want, "unknown") == 0 || strcmp(got, "unknown") == 0) return 1;
    if (strcmp(want, "any") == 0 || strcmp(got, "any") == 0) return 1;
    if (strcmp(want, "float") == 0 && strcmp(got, "int") == 0) return 1;
    char wb[128], gb[128];
    char wa[8][128], ga[8][128];
    int wn = uniTypeParts(want, wb, wa, 8);
    int gn = uniTypeParts(got, gb, ga, 8);
    if (strcmp(wb, gb) != 0 || wn != gn) return 0;
    for (int i = 0; i < wn; i++) {
        if (!uniTypeNameCompatible(wa[i], ga[i])) return 0;
    }
    return 1;
}
static V uniCheckType(V v, V wantObj, V allowedObj) {
    char* want = uniToStr(wantObj);
    char* allowed = uniToStr(allowedObj);
    char base[128];
    char args[8][128];
    int argc = uniTypeParts(want, base, args, 8);
    int ok = 1;
    if (strcmp(base, "any") == 0 || strcmp(base, "unknown") == 0) {
        free(want); free(allowed);
        return v;
    } else if (strcmp(base, "int") == 0) {
        ok = v.p->t == 2 && v.p->n == floor(v.p->n);
    } else if (strcmp(base, "float") == 0) {
        ok = v.p->t == 2;
    } else if (strcmp(base, "string") == 0) {
        ok = v.p->t == 3;
    } else if (strcmp(base, "bool") == 0) {
        ok = v.p->t == 1;
    } else if (strcmp(base, "null") == 0 || strcmp(base, "void") == 0) {
        ok = v.p->t == 0;
    } else if (strcmp(base, "list") == 0) {
        ok = v.p->t == 4;
        if (ok && argc > 0) {
            for (int i = 0; i < v.p->len; i++) uniCheckType(v.p->items[i], vstr(args[0]), vstr(""));
        }
    } else if (strcmp(base, "dict") == 0) {
        ok = v.p->t == 5;
        if (ok && argc > 1) {
            for (int i = 0; i < v.p->mlen; i++) {
                if (strcmp(v.p->keys[i], "__class") == 0 || strcmp(v.p->keys[i], "__typeArgs") == 0) continue;
                uniCheckType(v.p->vals[i], vstr(args[1]), vstr(""));
            }
        }
    } else {
        if (allowed[0] == 0) {
            free(want); free(allowed);
            return v;
        }
        ok = v.p->t == 5;
        if (ok) {
            V cls = uniGet(v, vstr("__class"));
            ok = 0;
            char allowedCopy[512];
            strncpy(allowedCopy, allowed, 511); allowedCopy[511] = 0;
            char* save = NULL;
            for (char* name = strtok_r(allowedCopy, ",", &save); name; name = strtok_r(NULL, ",", &save)) {
                if (cls.p->t == 3 && strcmp(cls.p->s, name) == 0) ok = 1;
            }
            if (ok && argc > 0) {
                V tags = uniGet(v, vstr("__typeArgs"));
                if (tags.p->t == 4) {
                    if (tags.p->len != argc) {
                        ok = 0;
                    } else {
                        for (int i = 0; i < argc; i++) {
                            char* tag = uniToStr(tags.p->items[i]);
                            if (!uniTypeNameCompatible(args[i], tag)) ok = 0;
                            free(tag);
                        }
                    }
                } else {
                    V tagList = vmake(4);
                    tagList.p->cap = argc > 8 ? argc : 8;
                    tagList.p->len = argc;
                    tagList.p->items = (V*)calloc(tagList.p->cap, sizeof(V));
                    for (int i = 0; i < argc; i++) tagList.p->items[i] = vstr(args[i]);
                    uniSet(v, vstr("__typeArgs"), tagList);
                }
            }
        }
    }
    if (!ok) {
        char actual[256];
        uniActualType(v, actual, sizeof(actual));
        char msg[640];
        snprintf(msg, sizeof(msg), "型検査エラー: 期待 %s、実際 %s", want, actual);
        free(want); free(allowed);
        uniThrow(vstr(msg));
    }
    free(want); free(allowed);
    return v;
}
static double uniAsDouble(V v) {
    if (v.p->t == 2) return v.p->n;
    char actual[256]; uniActualType(v, actual, sizeof(actual));
    char msg[512]; snprintf(msg, sizeof(msg), "型検査エラー: 期待 float、実際 %s", actual);
    uniThrow(vstr(msg));
    return 0;
}
static char* uniAsString(V v) {
    if (v.p->t == 3) return v.p->s;
    char actual[256]; uniActualType(v, actual, sizeof(actual));
    char msg[512]; snprintf(msg, sizeof(msg), "型検査エラー: 期待 string、実際 %s", actual);
    uniThrow(vstr(msg));
    return NULL;
}
static bool uniAsBool(V v) {
    if (v.p->t == 1) return v.p->b;
    char actual[256]; uniActualType(v, actual, sizeof(actual));
    char msg[512]; snprintf(msg, sizeof(msg), "型検査エラー: 期待 bool、実際 %s", actual);
    uniThrow(vstr(msg));
    return false;
}

V total(V xs);

V total(V xs) {
    V sum = vnum(0.0);
    { V _iter1 = xs;
        for (int _i1 = 0; _i1 < uniListLen(_iter1); _i1++) {
            V x = uniIndexNum(_iter1, _i1);
            sum = uniAdd(sum, x);
        }
    }
    return sum;
}
int main() {
    V name = vstr("UniLang");
    V scores = vlist(3, vnum(80.0), vnum(90.0), vnum(100.0));
    uniPrint(1, uniAdd(vstr("Hello, "), name));
    uniPrint(1, total(scores));
    uniPrint(1, uniLen(scores));
    if (uniTruthy(uniGe(total(scores), vnum(270.0)))) {
        uniPrint(1, vstr("excellent"));
    } else {
        uniPrint(1, vstr("keep going"));
    }
    V i = vnum(0.0);
    while (uniTruthy(uniLt(i, vnum(3.0)))) {
        uniPrint(1, i);
        i = uniAdd(i, vnum(1.0));
    }
    return 0;
}
