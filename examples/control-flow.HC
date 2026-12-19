I32 main()
{
    I64 n = 3;

    switch (n) {
        case 1...5:
            "range:%d\n", n;
            break;
        default:
            "default\n";
    }

    goto finish;
    "skipped\n";
finish:
    "goto:ok\n";
    return 0;
}
