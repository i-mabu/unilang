name = "UniLang"
scores = [80, 90, 100]
def total(xs)
    sum = 0
    for x in xs
        sum = (sum + x)
    end
    return sum
end
puts ("Hello, " + name)
puts total(scores)
puts (scores).length
if (total(scores) >= 270)
    puts "excellent"
else
    puts "keep going"
end
i = 0
while (i < 3)
    puts i
    i = (i + 1)
end
