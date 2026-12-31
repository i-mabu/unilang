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
        case 5: { char* j = uniJoin(v.p->vals, v.p->mlen, ", ", 1, v.p->keys); char* o = (char*)malloc(strlen(j) + 3); sprintf(o, "{%s}", j); free(j); return o; }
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
