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

name = "UniLang"
scores = [80, 90, 100]
def total(xs):
    sum = 0
    for x in xs:
        sum = uni_add(sum, x)
    return sum
uni_print(uni_add("Hello, ", name))
uni_print(total(scores))
uni_print(uni_len(scores))
if (total(scores) >= 270):
    uni_print("excellent")
else:
    uni_print("keep going")
i = 0
while (i < 3):
    uni_print(i)
    i = uni_add(i, 1)
