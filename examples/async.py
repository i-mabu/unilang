import asyncio
async def fetch(x):
    return (x * 2)
async def main2():
    a = (await fetch(21))
    print(a)
    return (a + 1)
async def __uni_main():
    print((await main2()))
asyncio.run(__uni_main())
