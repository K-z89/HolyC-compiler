// holycc v0.2 feature tour: things real HolyC does that plain C doesn't.

U0 Banner(U8 *who = "holycc", I64 times = 2)   // default arguments
{
    I64 i;
    for (i = 0; i < times; i++)
        "Hello from %s! (%d)\n", who, i;        // bare string == Print()
}

I32 main()
{
    I64 x = 7;
    I64 bits = 0;

    Banner();
    Banner("TempleOS-style", 1);

    "2`10 = %d\n", 2`10;                        // backtick power operator
    if (0 < x < 10) "x is in (0, 10)\n";        // chained comparison

    x <<= 2; x %= 5; x |= 8;                    // more compound assignments
    "x = %d, sizeof(I64) = %d\n", x, sizeof(I64);

    Bts(&bits, 3);                              // real HolyC bit ops
    Bts(&bits, 5);
    "Bt(3)=%d Bt(4)=%d Bsf=%d Bsr=%d\n", Bt(&bits, 3), Bt(&bits, 4), Bsf(bits), Bsr(bits);

    "The oracle says: %s\n", GodWord();
    return 0;
}
