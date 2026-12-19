// for and while loops.
I32 main()
{
    I32 i;

    for (i = 1; i <= 5; i++)
        "%d ", i;
    "\n";

    i = 3;
    while (i > 0)
    {
        "Countdown: %d\n", i;
        i--;
    }
    return 0;
}
