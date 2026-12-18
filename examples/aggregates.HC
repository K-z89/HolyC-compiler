// Named aggregate types can be used before their textual declaration.
I64 PointValue(Point *p)
{
    return p->x + p->y;
}

class Point
{
    I64 x;
    I64 y;
};

I32 main()
{
    Point p;
    p.x = 18;
    p.y = 24;
    "Point value: %d\n", PointValue(&p);
    return 0;
}
