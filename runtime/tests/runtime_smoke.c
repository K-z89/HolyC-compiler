#include <stdio.h>
#include <stdlib.h>
#include <stdint.h>
#include <stdbool.h>
#include <string.h>
typedef uint8_t U8; typedef uint32_t U32; typedef uint64_t U64;
typedef int64_t I64; typedef double F64;
#include "../holycc_runtime.h"

int main(void) {
    U8 bits[2] = {0};
    if (Bts(bits, 9) != 0 || Bt(bits, 9) != 1) return 1;
    if (Btc(bits, 9) != 1 || Bt(bits, 9) != 0) return 2;
    if (Bts(bits, 3) != 0 || Btr(bits, 3) != 1) return 3;
    if (Bt(NULL, 0) || Bts(NULL, -1) || Btr(NULL, -1) || Btc(NULL, -1)) return 40;
    if (BitSet(0, 5) != 32 || BitClr(32, 5) != 0 || BitTest(32, 5) != 1) return 38;
    if (BitSet(7, 64) != 7 || BitClr(7, -1) != 7 ||
        BitTest(UINT64_MAX, 64) != 0 || BitTest(UINT64_MAX, -1) != 0) return 39;
    const I64 ranges[][2] = {{0, 10}, {-10, 10}, {-100, -1}, {100, 200}, {10, -10}};
    for (size_t range = 0; range < sizeof(ranges) / sizeof(ranges[0]); ++range) {
        I64 lo = ranges[range][0] < ranges[range][1] ? ranges[range][0] : ranges[range][1];
        I64 hi = ranges[range][0] < ranges[range][1] ? ranges[range][1] : ranges[range][0];
        for (int repeat = 0; repeat < 1000; ++repeat) {
            I64 value = RandRange(ranges[range][0], ranges[range][1]);
            if (value < lo || value > hi) return 41;
        }
    }
    if (RandRange(7, 7) != 7) return 42;
    for (int repeat = 0; repeat < 1000; ++repeat) {
        I64 full = RandRange(INT64_MIN, INT64_MAX);
        I64 near_min = RandRange(INT64_MIN, INT64_MIN + 1);
        I64 near_max = RandRange(INT64_MAX - 1, INT64_MAX);
        if (near_min < INT64_MIN || near_min > INT64_MIN + 1 ||
            near_max < INT64_MAX - 1 || near_max > INT64_MAX) return 43;
        (void)full;
    }
    for (int i = 0; i < 100; ++i) {
        I64 random = RandRange(0, INT64_C(4294967295));
        if (random < 0 || random > INT64_C(4294967295)) return 44;
    }
    if (holycc_ipow(2, 10) != 1024) return 4;
    I64 sign_value = 0;
    if (Sign(sign_value++) != 0 || sign_value != 1) return 46;
    if (Abs(-1.5) != 1.5 || Abs(-7) != 7) return 47;
    Sleep(0);
    Sleep(-1);
    if (Clamp(12, 0, 10) != 10 || Clamp(-2, 0, 10) != 0) return 5;
    if (Lerp(2.0, 6.0, 0.5) != 4.0 || Mod(7.0, 4.0) != 3.0 || !IsFinite(1.0)) return 21;
    if (StrLen("holycc") != 6 || StrCmp("a", "b") >= 0) return 6;
    char *copy = StrNew("runtime-ok");
    if (!copy || StrCmp(copy, "runtime-ok") != 0) return 7;
    Free(copy);
    char *dup = StrDup("portable");
    if (!dup || StrCmp(dup, "portable") != 0) return 14;
    Free(dup);
    U32 *array = (U32 *)CAllocArray(4, sizeof(U32));
    if (!array) return 15;
    array[2] = 42;
    if (array[2] != 42) return 16;
    U32 *grown = (U32 *)ReAllocArray(array, 8, sizeof(U32));
    if (!grown || grown[2] != 42) { Free(grown ? grown : array); return 17; }
    Free(grown);
    if (MAllocArray(SIZE_MAX, 2) != NULL) return 18;
    if (!MemEq("abc", "abc", 3) || MemEq("abc", "abd", 3)) return 19;
    if (!IsAlpha('A') || !IsDigit('7') || !IsSpace(' ')) return 20;
    if (ToUpper((signed char)0xFF) != 0xFF || ToLower((signed char)0xFF) != 0xFF) return 48;
    char bounded[5];
    StrNCpy(bounded, "abcdef", sizeof(bounded));
    if (StrCmp(bounded, "abcd") != 0) return 8;
    U8 overlap[] = "12345";
    MemMove(overlap + 1, overlap, 4);
    if (MemCmp(overlap, "11234", 5) != 0) return 9;
    if (StrToU64("0xFF") != 255 || StrToI64Base("101", 2) != 5) return 10;
    FILE *tmp = tmpfile();
    if (!tmp) return 11;
    if (FileWrite(tmp, "ok", 2) != 2 || FileSeek(tmp, 0, SEEK_SET) != 0) return 12;
    char readback[3] = {0};
    if (FileRead(tmp, readback, 2) != 2 || StrCmp(readback, "ok") != 0) return 13;
    FileClose(tmp);
    char trim_buf[] = "  HolyCC  ";
    if (StrCmp(StrTrim(trim_buf), "HolyCC") != 0) return 22;
    if (!StrStartsWith("HolyCompiler", "Holy") || !StrEndsWith("HolyCompiler", "Compiler")) return 23;
    if (StrHash("abc") != StrHash("abc") || StrHash("abc") == StrHash("abd")) return 24;
    char *replaced = StrReplace("a-b-a", "a", "xyz");
    if (!replaced || StrCmp(replaced, "xyz-b-xyz") != 0) return 25;
    Free(replaced);
    U64 bits64 = UINT64_C(0x123456789ABCDEF0);
    if (RotL64(RotR64(bits64, 13), 13) != bits64) return 26;
    char left[] = "left", right[] = "rite";
    MemSwap(left, right, 4);
    if (StrCmp(left, "rite") || StrCmp(right, "left")) return 27;
    FILE *all = tmpfile();
    if (!all || FileWriteAll(all, "binary\0data", 11) != 11 || FileSeek(all, 0, SEEK_SET) != 0) return 28;
    void *all_data = NULL;
    if (FileReadAll(all, &all_data) != 11 || !all_data || memcmp(all_data, "binary\0data", 11) != 0) return 29;
    Free(all_data); FileClose(all);

    /* 5.0 arena allocator: alignment, growth and bulk reset. */
    HolyCCArena arena; ArenaInit(&arena, 128);
    U32 *arena_words = (U32*)ArenaAllocAligned(&arena, 4 * sizeof(U32), _Alignof(U32));
    void *over_aligned = ArenaAllocAligned(&arena, 17, 64);
    char *arena_text = (char*)ArenaAlloc(&arena, 6);
    if (!arena_words || !over_aligned || !arena_text ||
        ((uintptr_t)arena_words % _Alignof(U32)) != 0 || ((uintptr_t)over_aligned % 64) != 0) return 30;
    arena_words[2] = 77; memcpy(arena_text, "arena", 6);
    if (arena_words[2] != 77 || StrCmp(arena_text, "arena") != 0) return 31;
    ArenaReset(&arena);

    /* Growable byte buffer, including embedded NUL bytes. */
    HolyCCBuffer buffer = {0};
    const U8 payload[] = {'A', 0, 'B', 'C'};
    if (!BufferAppend(&buffer, payload, sizeof(payload)) || buffer.len != 4 ||
        memcmp(buffer.data, payload, 4) != 0) return 32;
    BufferClear(&buffer);
    if (buffer.len != 0 || !BufferAppend(&buffer, "ok", 2)) return 33;
    BufferFree(&buffer);
    if (buffer.data || buffer.len || buffer.capacity) return 34;

    HolyCCBuffer self_append = {0};
    char initial[60];
    memset(initial, 'a', sizeof(initial));
    if (!BufferAppend(&self_append, initial, sizeof(initial))) return 44;
    const unsigned char *old_data = self_append.data;
    if (!BufferAppend(&self_append, old_data, self_append.len) ||
        self_append.len != 2 * sizeof(initial) ||
        memcmp(self_append.data, self_append.data + sizeof(initial), sizeof(initial)) != 0) return 45;
    BufferFree(&self_append);

    if (CRC32("123456789", 9) != UINT32_C(0xCBF43926)) return 35;
    if (!UTF8Valid("HolyCC", 6) || !UTF8Valid("\xD9\x85\xD8\xB1\xD8\xAD\xD8\xA8\xD8\xA7", 10) ||
        UTF8Valid("\xC0\xAF", 2) || UTF8Valid("\xED\xA0\x80", 3)) return 36;
    if (StrCmp(PathExtension("src/main.HC"), ".HC") != 0 ||
        !PathHasExtension("src/main.HC", "hc") || PathHasExtension("README", "md")) return 37;
    puts("runtime smoke: ok");
    return 0;
}
