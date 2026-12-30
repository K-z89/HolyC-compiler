// HolyC shell style: paren-less function calls, plus the preprocessor
// stringification (#) and token-pasting (##) operators.
#define STR(x) #x
#define CAT(a, b) a##b
#define MAKE_GETTER(name, value) I64 Get##name() { return value; }

MAKE_GETTER(Answer, 42)

U0 Greet()
{
    "hello from a paren-less call\n";
}

U0 Banner(U8 *text = "default banner")
{
    "%s\n", text;
}

I32 main()
{
    I64 my_var = 5;
    Greet;
    Banner;
    "str=%s\n", STR(hello   world);
    "cat=%lld\n", CAT(my_, var);
    "answer=%lld\n", GetAnswer();
    return 0;
}
