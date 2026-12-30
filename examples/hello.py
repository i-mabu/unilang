name = "UniLang"
scores = [80, 90, 100]
def total(xs):
    sum = 0
    for x in xs:
        sum = (sum + x)
    return sum
print(("Hello, " + name))
print(total(scores))
print(len(scores))
if (total(scores) >= 270):
    print("excellent")
else:
    print("keep going")
i = 0
while (i < 3):
    print(i)
    i = (i + 1)
