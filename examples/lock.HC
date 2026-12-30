// `lock { ... }` runs its body under one global recursive mutex, so
// Spawn threads cannot interleave inside it. The final count is exact.
I64 counter;

U0 Worker(I64 rounds)
{
    I64 i;
    for (i = 0; i < rounds; i++) {
        lock {
            counter = counter + 1;
        }
    }
}

I32 main()
{
    I64 a = Spawn(Worker, 5000);
    I64 b = Spawn(Worker, 5000);
    I64 c = Spawn(Worker, 5000);
    I64 d = Spawn(Worker, 5000);
    Wait(a);
    Wait(b);
    Wait(c);
    Wait(d);
    // Nested lock in the same thread is fine (recursive mutex),
    // and the prefix form locks a single statement.
    lock {
        lock counter = counter + 1;
    }
    "counter=%lld\n", counter;
    return 0;
}
