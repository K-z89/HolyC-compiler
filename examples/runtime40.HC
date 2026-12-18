I32 main()
{
    U8 text[32] = "  HolyCC  ";
    StrTrim(text);
    Print("trimmed=%s\n", text);
    Print("prefix=%d suffix=%d\n", StrStartsWith(text, "Holy"), StrEndsWith(text, "CC"));
    Print("hash=%llu\n", StrHash(text));
    U8 *changed = (U8 *)StrReplace(text, "CC", "Compiler");
    if (changed) {
        Print("replace=%s\n", changed);
        Free(changed);
    }
    return 0;
}
