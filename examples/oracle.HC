// The oracle: GodWords(n) prints n random words, TempleOS-style.
// Output is nondeterministic, so this example has no .expected file.
I32 main()
{
    Print("The oracle speaks:\n");
    GodWords(12);
    Print("One more word: %s\n", GodWord());
    return 0;
}
