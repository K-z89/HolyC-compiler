// Demonstrates #define, #ifdef/#else/#endif and #include.
#include "math.HC"
#define LIMIT 5
#define VERBOSE

I64 main()
{
    I64 i;
    I64 total = 0;
    for (i = 1; i <= LIMIT; i++) {
        total += Square(i);
    }
#ifdef VERBOSE
    "sum of squares up to %d = %d\n", LIMIT, total;
#else
    "quiet\n";
#endif
    return 0;
}
