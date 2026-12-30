// TempleOS graphics: a 640x480 canvas, 16 colors.
// Run it in `holycc editor` to see the drawing; in a plain terminal the
// Gr* calls are silent no-ops and only the final Print shows.
I32 main()
{
    I64 i;
    GrClear(LTBLUE);                       // sky
    GrCircle(560, 80, 40, YELLOW);         // sun
    GrRect(0, 380, 640, 100, GREEN);       // ground

    // The little temple: steps, pillars, roof and a cross.
    GrRect(220, 350, 200, 12, LTGRAY);
    GrRect(240, 338, 160, 12, WHITE);
    for (i = 0; i < 5; i++)
        GrRect(252 + i * 34, 258, 14, 80, WHITE);
    GrLine(230, 258, 320, 208, BROWN);
    GrLine(410, 258, 320, 208, BROWN);
    GrLine(230, 258, 410, 258, BROWN);
    GrLine(320, 208, 320, 168, YELLOW);    // cross, vertical
    GrLine(306, 182, 334, 182, YELLOW);    // cross, horizontal

    // Stars / sparkles and a caption.
    for (i = 0; i < 24; i++)
        GrPlot(20 + i * 26, 30 + (i * 37) % 90, WHITE);
    GrText(252, 440, WHITE, "HOLYCC TEMPLE");

    Print("drawn\n");
    return 0;
}
