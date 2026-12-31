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
uni_print(d.speak())
uni_print(identity(42))
uni_print(Box("hi").get())
