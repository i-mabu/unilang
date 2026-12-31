function uniStr(v: any): string {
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

function uniTypeParts(t: string): [string, string[]] {
    const i = t.indexOf("<");
    if (i < 0 || !t.endsWith(">")) return [t, []];
    const inner = t.slice(i + 1, -1);
    const args: string[] = [];
    let depth = 0;
    let start = 0;
    for (let j = 0; j < inner.length; j++) {
        const c = inner[j];
        if (c === "<") depth++;
        else if (c === ">") depth--;
        else if (c === "," && depth === 0) {
            args.push(inner.slice(start, j).trim());
            start = j + 1;
        }
    }
    args.push(inner.slice(start).trim());
    return [t.slice(0, i), args];
}
function uniActualType(v: any): string {
    if (v === null || v === undefined) return "null";
    if (typeof v === "boolean") return "bool";
    if (typeof v === "number") return Number.isInteger(v) ? "int" : "float";
    if (typeof v === "string") return "string";
    if (Array.isArray(v)) return "list";
    if (typeof v === "object") {
        const cls = v.__class ?? v.constructor?.name;
        if (cls && cls !== "Object") {
            if (Array.isArray(v.__typeArgs) && v.__typeArgs.length > 0) {
                return cls + "<" + v.__typeArgs.join(",") + ">";
            }
            return cls;
        }
        return "dict";
    }
    return typeof v;
}
function uniTypeNameCompatible(want: string, got: string): boolean {
    if (want === got || want === "unknown" || got === "unknown" || want === "any" || got === "any") return true;
    if (want === "float" && got === "int") return true;
    const [wb, wa] = uniTypeParts(want);
    const [gb, ga] = uniTypeParts(got);
    if (wb !== gb || wa.length !== ga.length) return false;
    return wa.every((a, i) => uniTypeNameCompatible(a, ga[i]));
}
function uniCheckType(v: any, want: string, allowed: string): any {
    const [base, args] = uniTypeParts(want);
    let ok = true;
    switch (base) {
        case "any":
        case "unknown":
            return v;
        case "int":
            ok = typeof v === "number" && Number.isInteger(v);
            break;
        case "float":
            ok = typeof v === "number";
            break;
        case "string":
            ok = typeof v === "string";
            break;
        case "bool":
            ok = typeof v === "boolean";
            break;
        case "null":
        case "void":
            ok = v === null || v === undefined;
            break;
        case "list":
            ok = Array.isArray(v);
            if (ok && args.length > 0) {
                for (const e of v) uniCheckType(e, args[0], "");
            }
            break;
        case "dict":
            ok = typeof v === "object" && v !== null && !Array.isArray(v);
            if (ok && args.length > 1) {
                for (const k of Object.keys(v)) {
                    if (k === "__class" || k === "__typeArgs") continue;
                    uniCheckType(v[k], args[1], "");
                }
            }
            break;
        default: {
            if (allowed === "") return v;
            const cls = (typeof v === "object" && v !== null) ? (v.__class ?? v.constructor?.name) : undefined;
            ok = typeof cls === "string" && allowed.split(",").includes(cls);
            if (ok && args.length > 0) {
                if (Array.isArray(v.__typeArgs)) {
                    ok = v.__typeArgs.length === args.length &&
                        args.every((a, i) => uniTypeNameCompatible(a, String(v.__typeArgs[i])));
                } else {
                    Object.defineProperty(v, "__typeArgs", {
                        value: [...args], enumerable: false, writable: true, configurable: true,
                    });
                }
            }
        }
    }
    if (!ok) throw "型検査エラー: 期待 " + want + "、実際 " + uniActualType(v);
    return v;
}

let name: string = "UniLang";
let scores: number[] = [80, 90, 100];
function total(xs: number[]): number {
    let sum: number = 0;
    for (let x of xs) {
        sum = uniAdd(sum, x);
    }
    return sum;
}
uniPrint(uniAdd("Hello, ", name));
uniPrint(total(scores));
uniPrint(uniLen(scores));
if ((total(scores) >= 270)) {
    uniPrint("excellent");
} else {
    uniPrint("keep going");
}
let i: number = 0;
while ((i < 3)) {
    uniPrint(i);
    i = uniAdd(i, 1);
}
