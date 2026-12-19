// Function calls and default arguments.
U0 Greet(U8 *name = "world")
{
    "Hello, %s!\n", name;
}

I32 Square(I32 value)
{
    return value * value;
}

I32 main()
{
    Greet();
    Greet("Terry");
    "Square(7): %d\n", Square(7);
    return 0;
}
