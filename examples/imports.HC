// Build with: holycc examples/imports.HC -I examples/lib -o imports --run
import "math.HC";

I64 main()
{
    Print("Square(12) = %lld\n", Square(12));
    return 0;
}
