def uni_str(v)
    return "null" if v.nil?
    return v ? "true" : "false" if v.is_a?(TrueClass) || v.is_a?(FalseClass)
    if v.is_a?(Float)
        return "NaN" if v.nan?
        return "+Inf" if v == Float::INFINITY
        return "-Inf" if v == -Float::INFINITY
        return v.to_i.to_s if v == v.truncate
        return v.to_s
    end
    return v if v.is_a?(String)
    return "[" + v.map { |x| uni_str(x) }.join(", ") + "]" if v.is_a?(Array)
    if v.is_a?(Hash)
        return "<lambda>" if v.key?("__uni_lambda") && v.key?("__uni_env")
        parts = []
        v.each { |k, x| parts << (k.to_s + ": " + uni_str(x)) unless k.to_s.start_with?("_uni_priv_") }
        return "{" + parts.join(", ") + "}"
    end
    return "<task>" if defined?(UniTask) && v.is_a?(UniTask)
    return v.to_s if v.is_a?(Numeric)
    parts = []
    v.instance_variables.each do |name|
        key = name.to_s[1..-1]
        parts << (key + ": " + uni_str(v.instance_variable_get(name))) unless key.start_with?("_uni_priv_")
    end
    "{" + parts.join(", ") + "}"
end
def uni_print(*args)
    puts args.map { |a| uni_str(a) }.join(" ")
    nil
end
def uni_len(v)
    return v.length if v.is_a?(String) || v.is_a?(Array) || v.is_a?(Hash)
    if !v.nil? && !v.is_a?(TrueClass) && !v.is_a?(FalseClass) && !v.is_a?(Numeric) && !(defined?(UniTask) && v.is_a?(UniTask))
        return v.instance_variables.count { |name| !name.to_s[1..-1].start_with?("_uni_priv_") }
    end
    raise TypeError, "len: 対象外の型です"
end
def uni_add(a, b)
    return uni_str(a) + uni_str(b) if a.is_a?(String) || b.is_a?(String)
    a + b
end

name = "UniLang"
scores = [80, 90, 100]
def total(xs)
    sum = 0
    for x in xs
        sum = uni_add(sum, x)
    end
    return sum
end
uni_print(uni_add("Hello, ", name))
uni_print(total(scores))
uni_print(uni_len(scores))
if (total(scores) >= 270)
    uni_print("excellent")
else
    uni_print("keep going")
end
i = 0
while (i < 3)
    uni_print(i)
    i = uni_add(i, 1)
end
