function uniStr(v) {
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
        const parts = [];
        for (const k of Object.keys(v)) {
            if (k.startsWith("_uni_priv_") || k === "__class" || k === "__typeArgs") continue;
            parts.push(k + ": " + uniStr(v[k]));
        }
        return "{" + parts.join(", ") + "}";
    }
    return String(v);
}
function uniPrint(...args) {
    console.log(args.map(uniStr).join(" "));
    return null;
}
function uniLen(v) {
    if (typeof v === "string") return [...v].length;
    if (Array.isArray(v)) return v.length;
    if (typeof v === "object" && v !== null && !(typeof Promise !== "undefined" && v instanceof Promise)) {
        return Object.keys(v).filter((k) => !k.startsWith("_uni_priv_") && k !== "__class" && k !== "__typeArgs").length;
    }
    throw new TypeError("len: 対象外の型です");
}
function uniAdd(a, b) {
    if (typeof a === "string" || typeof b === "string") return uniStr(a) + uniStr(b);
    return a + b;
}

async function fetch(x) {
    return (x * 2);
}
async function main2() {
    let a = (await fetch(21));
    uniPrint(a);
    return uniAdd(a, 1);
}
(async () => {
    uniPrint((await main2()));
})();
