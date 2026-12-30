// TempleOS music: Play() hands a note string to the editor, which
// performs it with WebAudio. In a plain terminal it is a silent no-op.
I32 main()
{
    Play("C4 E4 G4 C5 G4 E4 C4");
    Beep(880, 150);
    Print("played\n");
    return 0;
}
