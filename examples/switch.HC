// holycc switch tour: fall-through, negative and character labels,
// shared case scope, float literals, exponents and in-range shifts.

I64 Classify(I64 v)
{
    I64 score = 0;
    switch (v) {
        case -1:
            score += 100;           // falls through into case 1
        case 1:
            score += 1;
            break;
        case 'a':
            score += 10;
            break;
        default:
            score = -5;
    }
    return score;
}

I32 main()
{
    F64 half = 10 / 4.0;            // must stay a double: 2.5
    F64 big  = 1e3;
    I64 shifted = 1 << 4;
    "%d %d %d %d\n", Classify(-1), Classify(1), Classify('a'), Classify(7);
    "%f %f %d\n", half, big, shifted;
    return 0;
}
