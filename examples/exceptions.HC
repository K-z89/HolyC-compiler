// TempleOS-style exceptions: try/catch/throw with except_argv.
U0 Risky(I64 n)
{
    if (n < 0)
        throw('NegArg');
    if (n == 0)
        throw(42);
    "risky ok %lld\n", n;
}

I64 Safe(I64 n)
{
    try {
        Risky(n);
        return 1;
    } catch {
        // except_argv holds the thrown value (TempleOS Fs->except_argv).
        "caught %lld\n", except_argv;
        return 0;
    }
}

I32 main()
{
    Safe(3);
    Safe(0);
    try {
        try {
            Risky(-1);
        } catch {
            "inner caught, rethrowing\n";
            throw;
        }
    } catch {
        "outer caught %lld\n", except_argv == 'NegArg';
    }
    "done\n";
    return 0;
}
