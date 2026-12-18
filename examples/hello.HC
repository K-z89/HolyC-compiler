U0 Greet(U8 *name)
{
    Print("Hello, %s!\n", name);
}

I32 Fib(I32 n)
{
    if (n < 2)
        return n;
    return Fib(n - 1) + Fib(n - 2);
}

I32 main()
{
    I32 i;
    Greet("world");
    for (i = 0; i < 10; i++)
        Print("Fib(%d) = %d\n", i, Fib(i));
    return 0;
}
