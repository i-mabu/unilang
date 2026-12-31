def uni_str(v):
    if v is None:
        return "null"
    if isinstance(v, bool):
        return "true" if v else "false"
    if isinstance(v, float):
        if v != v:
            return "NaN"
        if v == float("inf"):
            return "+Inf"
        if v == float("-inf"):
            return "-Inf"
        return str(int(v)) if v.is_integer() else repr(v)
    if isinstance(v, str):
        return v
    if isinstance(v, (list, tuple)):
        return "[" + ", ".join(uni_str(x) for x in v) + "]"
    if isinstance(v, dict):
        if "__uni_lambda" in v and "__uni_env" in v:
            return "<lambda>"
        return "{" + ", ".join(str(k) + ": " + uni_str(x) for k, x in v.items() if not str(k).startswith("_uni_priv_")) + "}"
    if type(v).__name__ == "coroutine":
        return "<task>"
    if hasattr(v, "__dict__"):
        return "{" + ", ".join(k + ": " + uni_str(x) for k, x in vars(v).items() if not k.startswith("_uni_priv_")) + "}"
    return str(v)
def uni_print(*args):
    print(" ".join(uni_str(a) for a in args))
def uni_len(v):
    if isinstance(v, (str, list, tuple, dict)):
        return len(v)
    if hasattr(v, "__dict__") and type(v).__name__ != "coroutine":
        return len([k for k in vars(v) if not k.startswith("_uni_priv_")])
    raise TypeError("len: 対象外の型です")
def uni_add(a, b):
    if isinstance(a, str) or isinstance(b, str):
        return uni_str(a) + uni_str(b)
    return a + b

def uni_type_parts(t):
    i = t.find("<")
    if i < 0 or not t.endswith(">"):
        return t, []
    inner = t[i + 1:-1]
    args = []
    depth = 0
    start = 0
    for j, c in enumerate(inner):
        if c == "<":
            depth += 1
        elif c == ">":
            depth -= 1
        elif c == "," and depth == 0:
            args.append(inner[start:j].strip())
            start = j + 1
    args.append(inner[start:].strip())
    return t[:i], args
def uni_actual_type(v):
    if v is None:
        return "null"
    if isinstance(v, bool):
        return "bool"
    if isinstance(v, int):
        return "int"
    if isinstance(v, float):
        return "int" if v == int(v) else "float"
    if isinstance(v, str):
        return "string"
    if isinstance(v, list):
        return "list"
    if isinstance(v, dict):
        cls = v.get("__class")
        if isinstance(cls, str):
            tags = v.get("__typeArgs")
            if isinstance(tags, list) and tags:
                return cls + "<" + ",".join(str(x) for x in tags) + ">"
            return cls
        return "dict"
    tags = getattr(v, "_uni_type_args", None)
    if isinstance(tags, list) and tags:
        return type(v).__name__ + "<" + ",".join(str(x) for x in tags) + ">"
    return type(v).__name__
def uni_type_name_compatible(want, got):
    if want == got or want in ("unknown", "any") or got in ("unknown", "any"):
        return True
    if want == "float" and got == "int":
        return True
    wb, wa = uni_type_parts(want)
    gb, ga = uni_type_parts(got)
    if wb != gb or len(wa) != len(ga):
        return False
    return all(uni_type_name_compatible(a, b) for a, b in zip(wa, ga))
def uniCheckType(v, want, allowed):
    base, args = uni_type_parts(want)
    ok = True
    if base in ("any", "unknown", ""):
        return v
    elif base == "int":
        ok = (isinstance(v, int) and not isinstance(v, bool)) or (isinstance(v, float) and v == int(v))
    elif base == "float":
        ok = (isinstance(v, (int, float)) and not isinstance(v, bool))
    elif base == "string":
        ok = isinstance(v, str)
    elif base == "bool":
        ok = isinstance(v, bool)
    elif base in ("null", "void"):
        ok = v is None
    elif base == "list":
        ok = isinstance(v, list)
        if ok and args:
            for e in v:
                uniCheckType(e, args[0], "")
    elif base == "dict":
        ok = isinstance(v, dict)
        if ok and len(args) > 1:
            for k, e in v.items():
                if k not in ("__class", "__typeArgs"):
                    uniCheckType(e, args[1], "")
    else:
        if allowed == "":
            return v
        allowed_names = allowed.split(",")
        if isinstance(v, dict):
            cls = v.get("__class")
            ok = cls in allowed_names
            if ok and args:
                tags = v.get("__typeArgs")
                if isinstance(tags, list):
                    ok = len(tags) == len(args) and all(uni_type_name_compatible(a, str(b)) for a, b in zip(args, tags))
                else:
                    v["__typeArgs"] = list(args)
        else:
            ok = type(v).__name__ in allowed_names
            if ok and args:
                tags = getattr(v, "_uni_type_args", None)
                if isinstance(tags, list):
                    ok = len(tags) == len(args) and all(uni_type_name_compatible(a, str(b)) for a, b in zip(args, tags))
                else:
                    try:
                        v._uni_type_args = list(args)
                    except Exception:
                        pass
    if not ok:
        raise Exception("型検査エラー: 期待 " + want + "、実際 " + uni_actual_type(v))
    return v
def uniCallValue(__uniF, __uniArgs):
    __uniId = None
    try:
        __uniId = __uniF["__uni_lambda"]
    except Exception as _ex:
        __uniCallErr = _ex.args[0] if _ex.args else str(_ex)
        __uniId = None
    if (__uniId == "Animal"):
        if (uni_len(__uniArgs) != 1):
            raise Exception(uni_add("引数の数が一致しません: ", __uniId))
        __uniCallResult = Animal(__uniArgs[0])
        uniCheckType(__uniCallResult, "Animal", "Animal,Dog")
        return __uniCallResult
    if (__uniId == "Dog"):
        if (uni_len(__uniArgs) != 1):
            raise Exception(uni_add("引数の数が一致しません: ", __uniId))
        __uniCallResult1 = Dog(__uniArgs[0])
        uniCheckType(__uniCallResult1, "Dog", "Dog")
        return __uniCallResult1
    if (__uniId == "identity"):
        if (uni_len(__uniArgs) != 1):
            raise Exception(uni_add("引数の数が一致しません: ", __uniId))
        return identity(__uniArgs[0])
    if (__uniId == "Box"):
        if (uni_len(__uniArgs) != 1):
            raise Exception(uni_add("引数の数が一致しません: ", __uniId))
        __uniCallResult2 = Box(__uniArgs[0])
        uniCheckType(__uniCallResult2, "Box<T>", "Box")
        return __uniCallResult2
    raise Exception("呼び出せない値です")
def uniCallMember(__uniObj, __uniMemberName, __uniMemberArgs):
    __uniMemberV = None
    __uniMemberV = None
    try:
        __uniMemberV = __uniObj[__uniMemberName]
    except Exception as _ex:
        __uniMemberErr = _ex.args[0] if _ex.args else str(_ex)
        __uniMemberV = None
    __uniMemberId = None
    try:
        __uniMemberId = __uniMemberV["__uni_lambda"]
    except Exception as _ex:
        __uniMemberErr = _ex.args[0] if _ex.args else str(_ex)
        __uniMemberId = None
    if ((((__uniMemberId == "Animal") or (__uniMemberId == "Dog")) or (__uniMemberId == "identity")) or (__uniMemberId == "Box")):
        return uniCallValue(__uniMemberV, __uniMemberArgs)
    if ((__uniMemberName == "speak") and (uni_len(__uniMemberArgs) == 0)):
        return __uniObj.speak()
    if ((__uniMemberName == "get") and (uni_len(__uniMemberArgs) == 0)):
        return __uniObj.get()
    raise Exception(uni_add("未定義のメソッド: ", __uniMemberName))
class Animal:
    def __init__(self, name):
        self.name = name
    def speak(self):
        return uni_add(self.name, " speaks")
class Dog(Animal):
    def __init__(self, name):
        super().__init__(name)
    def speak(self):
        return uni_add(super().speak(), " (wan)")
def identity(x):
    return x
class Box:
    def __init__(self, v):
        self.v = v
    def get(self):
        return self.v
d = Dog("Pochi")
uni_print(uniCallMember(d, "speak", []))
uni_print(identity(42))
uni_print(Box("hi").get())
