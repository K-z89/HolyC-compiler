// Spawn runs a function on a new thread; Wait joins it.
// Output is deterministic: results are printed only after joining.
I64 results[2];

U0 Worker(I64 slot)
{
    results[slot] = (slot + 1) * 10;
}

U0 Announce()
{
    "worker ready\n";
}

I32 main()
{
    I64 a = Spawn(Worker, 0);
    I64 b = Spawn(&Worker, 1);
    Wait(a);
    Wait(b);
    "results %lld %lld\n", results[0], results[1];
    I64 c = Spawn(Announce);
    Wait(c);
    return 0;
}
