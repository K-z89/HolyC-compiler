// Deterministic golden test for v0.2 language features.
U0 Banner(U8 *who = "holycc", I64 times = 2)
{
    I64 i;
    for (i = 0; i < times; i++)
        "Hello from %s! (%d)\n", who, i;
}

I32 main()
{
    I64 x = 7;
    I64 bits = 0;

    Banner();
    Banner("x", 1);
    "%d\n", 2`10;
    if (0 < x < 10) "in\n";
    x <<= 2;
    x %= 5;
    x |= 8;
    "%d %d\n", x, sizeof(I64);
    Bts(&bits, 3);
    Bts(&bits, 5);
    "%d %d %d %d\n", Bt(&bits, 3), Bt(&bits, 4), Bsf(bits), Bsr(bits);
    "%d\n", 2 + 3 * 4;
    return 0;
}
