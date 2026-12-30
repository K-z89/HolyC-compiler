// Single inheritance: `class Child : Parent { ... };`
// Parent fields come first in the child (flattened), so `dog.legs` works
// and a `Dog *` can be passed where an `Animal *` is expected.
class Animal
{
    I64 legs;
    I64 weight;
};

class Dog : Animal
{
    I64 good_boy_points;
};

class Puppy : Dog
{
    I64 naps_per_day;
};

I64 AnimalScore(Animal *a)
{
    return a->legs * 10 + a->weight;
}

I32 main()
{
    Puppy p;
    p.legs = 4;
    p.weight = 6;
    p.good_boy_points = 100;
    p.naps_per_day = 5;
    "legs=%lld weight=%lld points=%lld naps=%lld\n",
        p.legs, p.weight, p.good_boy_points, p.naps_per_day;
    "animal score: %lld\n", AnimalScore(&p);
    return 0;
}
