// Straight-line integer code that `holycc --ssa-opt` can simplify.
// The output must be identical with and without the optimizer.

I64 Mix(I64 x, I64 y)
{
    I64 a = x * y;
    I64 b = y * x;
    I64 c = 2 + 3;
    I64 d = a + b + c;
    d = d + 0;
    return d;
}

I64 Swap(I64 a, I64 b)
{
    I64 u = a + b;
    I64 w = a + b;
    I64 t = a;
    a = b;
    b = t;
    return a * 10 + b + (u - w);
}

I32 main()
{
    "%d\n", Mix(6, 7);
    "%d\n", Swap(3, 4);
    return 0;
}
