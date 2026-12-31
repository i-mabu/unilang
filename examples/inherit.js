function uniTypeParts(t) {
  const i = t.indexOf("<");
  if (i < 0 || !t.endsWith(">")) return [t, []];
  const inner = t.slice(i + 1, -1);
  const args = [];
  let depth = 0;
  let start = 0;
  for (let j = 0; j < inner.length; j++) {
    const c = inner[j];
    if (c === "<") depth++;
    else if (c === ">") depth--;
    else if (c === "," && depth === 0) { args.push(inner.slice(start, j).trim()); start = j + 1; }
  }
  args.push(inner.slice(start).trim());
  return [t.slice(0, i), args];
}
function uniActualType(v) {
  if (v === null || v === undefined) return "null";
  if (typeof v === "boolean") return "bool";
  if (typeof v === "number") return Number.isInteger(v) ? "int" : "float";
  if (typeof v === "string") return "string";
  if (Array.isArray(v)) return "list";
  if (typeof v === "object") {
    if (typeof v.__class === "string") {
      if (Array.isArray(v.__typeArgs) && v.__typeArgs.length > 0) return v.__class + "<" + v.__typeArgs.join(",") + ">";
      return v.__class;
    }
    const name = v.constructor && v.constructor.name ? v.constructor.name : "dict";
    if (name !== "Object" && Array.isArray(v.__typeArgs) && v.__typeArgs.length > 0) return name + "<" + v.__typeArgs.join(",") + ">";
    return name === "Object" ? "dict" : name;
  }
  return typeof v;
}
function uniTypeNameCompatible(want, got) {
  if (want === got || want === "unknown" || want === "any" || got === "unknown" || got === "any") return true;
  if (want === "float" && got === "int") return true;
  const wp = uniTypeParts(want);
  const gp = uniTypeParts(got);
  if (wp[0] !== gp[0] || wp[1].length !== gp[1].length) return false;
  for (let i = 0; i < wp[1].length; i++) {
    if (!uniTypeNameCompatible(wp[1][i], gp[1][i])) return false;
  }
  return true;
}
function uniCheckType(v, want, allowed) {
  const parts = uniTypeParts(want);
  const base = parts[0];
  const args = parts[1];
  let ok = true;
  if (base === "any" || base === "unknown" || base === "") return v;
  else if (base === "int") ok = typeof v === "number" && Number.isInteger(v);
  else if (base === "float") ok = typeof v === "number";
  else if (base === "string") ok = typeof v === "string";
  else if (base === "bool") ok = typeof v === "boolean";
  else if (base === "null" || base === "void") ok = v === null || v === undefined;
  else if (base === "list") {
    ok = Array.isArray(v);
    if (ok && args.length > 0) for (const e of v) uniCheckType(e, args[0], "");
  } else if (base === "dict") {
    ok = v !== null && typeof v === "object" && !Array.isArray(v);
    if (ok && args.length > 1) {
      for (const k of Object.keys(v)) {
        if (k !== "__class" && k !== "__typeArgs") uniCheckType(v[k], args[1], "");
      }
    }
  } else {
    if (allowed === "") return v;
    const allowedNames = allowed.split(",");
    if (v !== null && typeof v === "object" && typeof v.__class === "string") {
      ok = allowedNames.includes(v.__class);
      if (ok && args.length > 0) {
        if (Array.isArray(v.__typeArgs)) {
          ok = v.__typeArgs.length === args.length && args.every((a, i) => uniTypeNameCompatible(a, String(v.__typeArgs[i])));
        } else {
          v.__typeArgs = args.slice();
        }
      }
    } else if (v !== null && typeof v === "object") {
      const name = v.constructor && v.constructor.name ? v.constructor.name : "";
      ok = allowedNames.includes(name);
      if (ok && args.length > 0) {
        if (Array.isArray(v.__typeArgs)) {
          ok = v.__typeArgs.length === args.length && args.every((a, i) => uniTypeNameCompatible(a, String(v.__typeArgs[i])));
        } else {
          try { Object.defineProperty(v, "__typeArgs", { value: args.slice(), enumerable: false, writable: true }); } catch (e) {}
        }
      }
    } else {
      ok = false;
    }
  }
  if (!ok) throw "型検査エラー: 期待 " + want + "、実際 " + uniActualType(v);
  return v;
}
function uniCallValue(__uniF, __uniArgs) {
    let __uniId = null;
    try {
        __uniId = __uniF["__uni_lambda"];
    } catch (__uniCallErr) {
        __uniId = null;
    }
    if ((__uniId == "Animal")) {
        if (((__uniArgs).length != 1)) {
            throw ("引数の数が一致しません: " + __uniId);
        }
        let __uniCallResult = new Animal(__uniArgs[0]);
        uniCheckType(__uniCallResult, "Animal", "Animal,Dog");
        return __uniCallResult;
    }
    if ((__uniId == "Dog")) {
        if (((__uniArgs).length != 1)) {
            throw ("引数の数が一致しません: " + __uniId);
        }
        let __uniCallResult1 = new Dog(__uniArgs[0]);
        uniCheckType(__uniCallResult1, "Dog", "Dog");
        return __uniCallResult1;
    }
    if ((__uniId == "identity")) {
        if (((__uniArgs).length != 1)) {
            throw ("引数の数が一致しません: " + __uniId);
        }
        return identity(__uniArgs[0]);
    }
    if ((__uniId == "Box")) {
        if (((__uniArgs).length != 1)) {
            throw ("引数の数が一致しません: " + __uniId);
        }
        let __uniCallResult2 = new Box(__uniArgs[0]);
        uniCheckType(__uniCallResult2, "Box<T>", "Box");
        return __uniCallResult2;
    }
    throw "呼び出せない値です";
}
function uniCallMember(__uniObj, __uniMemberName, __uniMemberArgs) {
    let __uniMemberV = null;
    __uniMemberV = null;
    try {
        __uniMemberV = __uniObj[__uniMemberName];
    } catch (__uniMemberErr) {
        __uniMemberV = null;
    }
    let __uniMemberId = null;
    try {
        __uniMemberId = __uniMemberV["__uni_lambda"];
    } catch (__uniMemberErr) {
        __uniMemberId = null;
    }
    if (((((__uniMemberId == "Animal") || (__uniMemberId == "Dog")) || (__uniMemberId == "identity")) || (__uniMemberId == "Box"))) {
        return uniCallValue(__uniMemberV, __uniMemberArgs);
    }
    if (((__uniMemberName == "speak") && ((__uniMemberArgs).length == 0))) {
        return __uniObj.speak();
    }
    if (((__uniMemberName == "get") && ((__uniMemberArgs).length == 0))) {
        return __uniObj.get();
    }
    throw ("未定義のメソッド: " + __uniMemberName);
}
class Animal {
    constructor(name) {
        this.name = name;
    }
    speak() {
        return (this.name + " speaks");
    }
}
class Dog extends Animal {
    constructor(name) {
        super(name);
    }
    speak() {
        return (super.speak() + " (wan)");
    }
}
function identity(x) {
    return x;
}
class Box {
    constructor(v) {
        this.v = v;
    }
    get() {
        return this.v;
    }
}
let d = new Dog("Pochi");
console.log(uniCallMember(d, "speak", []));
console.log(identity(42));
console.log(new Box("hi").get());
