// `asm { "..." }` is a GNU inline-assembly passthrough: each string is
// emitted as __asm__ volatile("...") on x86_64/aarch64 and as a no-op on
// other architectures, so the program builds and runs anywhere.
// It is not a TempleOS assembler; operands/constraints are not supported.
I32 main()
{
    I64 i;
    for (i = 0; i < 3; i++) {
        asm { "nop" }
    }
    asm("nop");
    "asm ok\n";
    return 0;
}
