/* HolyCC portable runtime shim. Embedded into generated C by Rust. */
/* ---- holycc runtime shim: HolyC builtins -> C stdlib ---- */
#include <math.h>
#include <time.h>
#include <ctype.h>
#include <strings.h>
#include <unistd.h>
#include <errno.h>
#include <setjmp.h>
#include <pthread.h>

/* -- I/O -- */
#define Print printf
#define PutChar(c)       putchar(c)
#define GetChar()        getchar()
#define FileOpenRead(p)  fopen((const char*)(p), "rb")
#define FileOpenWrite(p) fopen((const char*)(p), "wb")
#define FileAppend(p)    fopen((const char*)(p), "ab")
#define FileClose(f)     fclose((FILE*)(f))
#define FileRead(f,b,n)  ((I64)fread((b), 1, (n), (FILE*)(f)))
#define FileWrite(f,b,n) ((I64)fwrite((b), 1, (n), (FILE*)(f)))
#define FileSize(p)      holycc_file_size((const char*)(p))
#define FileExists(p)    holycc_file_exists((const char*)(p))
#define FileSeek(f,o,w)  ((I64)fseek((FILE*)(f), (long)(o), (w)))
#define FileTell(f)      ((I64)ftell((FILE*)(f)))
#define FileFlush(f)     ((I64)fflush((FILE*)(f)))
#define FileRewind(f)    rewind((FILE*)(f))
#define FileEOF(f)       feof((FILE*)(f))
#define FileError(f)     ferror((FILE*)(f))

/* -- strings -- */
#define StrLen(s)        ((I64)strlen((const char*)(s)))
#define StrCpy(d, s)     strcpy((char*)(d), (const char*)(s))
#define StrCat(d, s)     strcat((char*)(d), (const char*)(s))
#define StrCmp(a, b)     ((I64)strcmp((const char*)(a), (const char*)(b)))
#define StrNCmp(a,b,n)   ((I64)strncmp((const char*)(a), (const char*)(b), (n)))
#define StrChr(s, c)     strchr((const char*)(s), (c))
#define StrStr(h, n)     strstr((const char*)(h), (const char*)(n))
#define StrToI64(s)      ((I64)atoll((const char*)(s)))
#define StrToF64(s)      atof((const char*)(s))
#define StrPrint         sprintf
#define StrToU64(s)      ((U64)strtoull((const char*)(s), NULL, 0))
#define StrToI64Base(s,b) ((I64)strtoll((const char*)(s), NULL, (int)(b)))
#define StrNCpy(d,s,n)   holycc_strncpy((char*)(d), (const char*)(s), (I64)(n))
#define StrCatN(d,s,n)   strncat((char*)(d), (const char*)(s), (size_t)(n))

/* -- memory -- */
#define MemCpy(d, s, n)  memcpy((d), (s), (n))
#define MemMove(d, s, n) memmove((d), (s), (n))
#define MemZero(d, n)    memset((d), 0, (n))
#define MemSet(d, v, n)  memset((d), (v), (n))
#define MemCmp(a, b, n)  ((I64)memcmp((a), (b), (n)))
#define MAlloc(n)        malloc(n)
#define CAlloc(n)        calloc(1, (n))
#define ReAlloc(p, n)    realloc((p), (n))
#define Free(p)          free(p)
#define MAllocArray(n,s) holycc_alloc_array((size_t)(n), (size_t)(s), 0)
#define CAllocArray(n,s) holycc_alloc_array((size_t)(n), (size_t)(s), 1)
#define ReAllocArray(p,n,s) holycc_realloc_array((p), (size_t)(n), (size_t)(s))
#define StrDup(s)        holycc_strdup((const char*)(s))
#define MemEq(a,b,n)     (memcmp((a), (b), (n)) == 0)

/* -- math -- */
#define Abs(x) _Generic((x), F64: fabs((F64)(x)), \
    default: ({ __typeof__(x) holycc_x_ = (x); \
    holycc_x_ < 0 ? (__typeof__(x))(-(U64)holycc_x_) : holycc_x_; }))
#define Min(a, b) ({ __typeof__(a) holycc_a_ = (a); __typeof__(b) holycc_b_ = (b); holycc_a_ < holycc_b_ ? holycc_a_ : holycc_b_; })
#define Max(a, b) ({ __typeof__(a) holycc_a_ = (a); __typeof__(b) holycc_b_ = (b); holycc_a_ > holycc_b_ ? holycc_a_ : holycc_b_; })
#define Lerp(a, b, t) ({ __typeof__(a) holycc_a_ = (a); holycc_a_ + (((b) - holycc_a_) * (t)); })
#define Mod(a, b)        fmod((F64)(a), (F64)(b))
#define Sqrt(x)          sqrt(x)
#define Pow(x, y)        pow((x), (y))
#define Floor(x)         floor(x)
#define Ceil(x)          ceil(x)
#define Sin(x)           sin(x)
#define Cos(x)           cos(x)
#define Tan(x)           tan(x)
#define ATan2(y, x)      atan2((y), (x))
#define Log(x)           log(x)
#define Log10(x)         log10(x)
#define Exp(x)           exp(x)
#define IsFinite(x)      isfinite(x)

/* -- randomness / time -- */
#define RandU32()        ((U32)rand())
static inline U64 holycc_random_u64(void) {
    U64 range = (U64)RAND_MAX + 1;
    unsigned bits = 0;
    while (range > 1) { ++bits; range >>= 1; }
    if (bits == 0) return 0;
    U64 mask = (UINT64_C(1) << bits) - 1;
    U64 value = 0;
    unsigned filled = 0;
    while (filled < 64) {
        U64 digit;
        do { digit = (U64)rand(); } while (digit > mask);
        unsigned take = bits < 64 - filled ? bits : 64 - filled;
        U64 part_mask = (UINT64_C(1) << take) - 1;
        value |= (digit & part_mask) << filled;
        filled += take;
    }
    return value;
}
static inline I64 holycc_i64_from_u64_bits(U64 value) {
    if (value <= (U64)INT64_MAX) return (I64)value;
    return INT64_MIN + (I64)(value - (UINT64_C(1) << 63));
}
static inline I64 HC_RandRange(I64 lo, I64 hi) {
    /* Bounds are inclusive. Reversed bounds are normalized by swapping them. */
    if (hi < lo) { I64 t = lo; lo = hi; hi = t; }
    U64 span = (U64)hi - (U64)lo + 1;
    if (span == 0) return holycc_i64_from_u64_bits(holycc_random_u64());
    /* Reject the incomplete low tail so the modulo result is unbiased. */
    U64 threshold = (U64)(0 - span) % span;
    U64 r;
    do { r = holycc_random_u64(); } while (r < threshold);
    return holycc_i64_from_u64_bits((U64)lo + (r % span));
}
#define RandRange(lo, hi) HC_RandRange((I64)(lo), (I64)(hi))
#define RandSeed(s)      srand((unsigned int)(s))
#define Now()            ((I64)time(NULL))

/* -- control / diagnostics -- */
#define Exit(code)       exit((int)(code))
#define Assert(cond)     do { if (!(cond)) { \
                              fprintf(stderr, "Assert failed: %s (%s:%d)\n", #cond, __FILE__, __LINE__); \
                              abort(); \
                          } } while (0)
#define DbgPrint(...)    fprintf(stderr, __VA_ARGS__)
#define Swap(T, a, b)    do { T holycc_tmp_ = (a); (a) = (b); (b) = holycc_tmp_; } while (0)

/* -- exceptions: try/catch/throw (TempleOS-style) --
   `throw(value)` unwinds to the nearest enclosing `try` in this thread;
   inside `catch` the value is readable as `except_argv` (I64, TempleOS's
   Fs->except_argv). A bare `throw;` rethrows. An uncaught throw prints the
   value and exits nonzero. Implemented with setjmp/longjmp, so the usual
   C rule applies: non-volatile locals modified inside `try` and read in
   `catch` may hold stale values after unwinding; prefer globals, heap or
   except_argv for data that must cross the handler. */
typedef struct HolyCCExcept {
    jmp_buf buf;
    struct HolyCCExcept *prev;
} HolyCCExcept;
static _Thread_local HolyCCExcept *holycc_except_top;
static _Thread_local I64 holycc_except_value;
static _Noreturn void holycc_throw(I64 value) {
    holycc_except_value = value;
    if (holycc_except_top) {
        longjmp(holycc_except_top->buf, 1);
    }
    /* Uncaught: show the number, plus the packed characters when the value
       looks like a TempleOS multi-char constant such as 'DivZero'. */
    char text[9];
    int n = 0, printable = value != 0;
    U64 bits = (U64)value;
    while (bits && n < 8) {
        unsigned char c = (unsigned char)(bits & 0xff);
        if (c < 32 || c > 126) { printable = 0; break; }
        text[n++] = (char)c;
        bits >>= 8;
    }
    text[n] = '\0';
    if (printable && n > 0)
        fprintf(stderr, "Unhandled exception: '%s' (%lld)\n", text, (long long)value);
    else
        fprintf(stderr, "Unhandled exception: %lld\n", (long long)value);
    exit(1);
}

/* -- concurrency: Spawn(Func, arg) / Wait(handle) --
   Spawn runs a HolyC function (zero or one parameter) on a new POSIX
   thread and returns an opaque I64 handle; Wait joins it and frees the
   handle. This is a portable approximation of TempleOS tasking, not a
   ring-0 task. Generated code links -pthread when Spawn is used. */
typedef struct HolyCCSpawn {
    pthread_t thread;
} HolyCCSpawn;
static inline I64 holycc_spawn(void *(*fn)(void *), I64 arg) {
    HolyCCSpawn *handle = (HolyCCSpawn *)malloc(sizeof(*handle));
    if (!handle) return 0;
    if (pthread_create(&handle->thread, NULL, fn, (void *)(intptr_t)arg) != 0) {
        free(handle);
        return 0;
    }
    return (I64)(intptr_t)handle;
}
static inline I64 holycc_wait(I64 handle_value) {
    HolyCCSpawn *handle = (HolyCCSpawn *)(intptr_t)handle_value;
    if (!handle) return -1;
    int rc = pthread_join(handle->thread, NULL);
    free(handle);
    return rc == 0 ? 0 : -1;
}
#define Wait(handle) holycc_wait((I64)(handle))

/* -- sorting / searching over plain arrays --
   (qsort's comparator takes `const void*`, so user comparators written in
   HolyC should take two `U8*`/`I64*`/etc and cast as needed - same contract
   as plain C's qsort.) */
#define Sort(base, n, size, cmp)   qsort((base), (size_t)(n), (size_t)(size), (cmp))
#define BSearch(key, base, n, size, cmp) \
    bsearch((key), (base), (size_t)(n), (size_t)(size), (cmp))

/* -- bit helpers -- */
static inline I64 holycc_bit_test(U64 value, I64 bit) {
    return bit < 0 || bit >= 64 ? 0 : (I64)((value >> (unsigned)bit) & 1);
}
static inline U64 holycc_bit_set(U64 value, I64 bit) {
    return bit < 0 || bit >= 64 ? value : value | (UINT64_C(1) << (unsigned)bit);
}
static inline U64 holycc_bit_clear(U64 value, I64 bit) {
    return bit < 0 || bit >= 64 ? value : value & ~(UINT64_C(1) << (unsigned)bit);
}
#define BitTest(x, n)    holycc_bit_test((U64)(x), (I64)(n))
#define BitSet(x, n)     holycc_bit_set((U64)(x), (I64)(n))
#define BitClr(x, n)     holycc_bit_clear((U64)(x), (I64)(n))
#define Clamp(x, lo, hi) ({ __typeof__(x) holycc_v_ = (x); \
    __typeof__(lo) holycc_l_ = (lo); __typeof__(hi) holycc_h_ = (hi); \
    holycc_v_ < holycc_l_ ? holycc_l_ : (holycc_v_ > holycc_h_ ? holycc_h_ : holycc_v_); })

/* -- HolyC power operator (the backtick): ints stay ints, floats use pow() -- */
static inline I64 holycc_ipow(I64 b, I64 e) {
    U64 r = 1, x = (U64)b;
    if (e < 0) return 0;
    while (e) { if (e & 1) r *= x; x *= x; e >>= 1; }
    return (I64)r;
}
#define HC_POW(a, b) _Generic((a), F64: pow((F64)(a), (F64)(b)), \
    default: _Generic((b), F64: pow((F64)(a), (F64)(b)), default: holycc_ipow((I64)(a), (I64)(b))))

/* -- real HolyC bit ops: act on a bit-array through a pointer, return the OLD bit -- */
static inline I64 Bt (void *a, I64 n) { return (!a || n < 0) ? 0 : ((((U8*)a)[n >> 3] >> (n & 7)) & 1); }
static inline I64 Bts(void *a, I64 n) { if (!a || n < 0) return 0; U8 *p = (U8*)a + (n >> 3); U8 m = (U8)(1u << (n & 7)); I64 o = (*p & m) != 0; *p |= m;  return o; }
static inline I64 Btr(void *a, I64 n) { if (!a || n < 0) return 0; U8 *p = (U8*)a + (n >> 3); U8 m = (U8)(1u << (n & 7)); I64 o = (*p & m) != 0; *p &= (U8)~m; return o; }
static inline I64 Btc(void *a, I64 n) { if (!a || n < 0) return 0; U8 *p = (U8*)a + (n >> 3); U8 m = (U8)(1u << (n & 7)); I64 o = (*p & m) != 0; *p ^= m;  return o; }
static inline I64 Bsf(I64 v) { return v ? (I64)__builtin_ctzll((unsigned long long)v) : -1; }
static inline I64 Bsr(I64 v) { return v ? 63 - (I64)__builtin_clzll((unsigned long long)v) : -1; }
#define BCnt(v)          ((I64)__builtin_popcountll((unsigned long long)(v)))

/* -- more math / conversion (HolyC names) -- */
#define Sqr(x) ({ __typeof__(x) holycc_x_ = (x); holycc_x_ * holycc_x_; })
#define Ln(x)            log(x)
#define Log10(x)         log10(x)
#define Exp(x)           exp(x)
#define Tan(x)           tan(x)
#define ATan(x)          atan(x)
#define Round(x)         round(x)
#define Sign(x) ({ __typeof__(x) holycc_sign_x_ = (x); \
    (holycc_sign_x_ > 0) - (holycc_sign_x_ < 0); })
#define ToI64(x)         ((I64)(x))
#define ToF64(x)         ((F64)(x))
#define ToUpper(c)       toupper((unsigned char)(c))
#define ToLower(c)       tolower((unsigned char)(c))
#define StrICmp(a, b)    ((I64)strcasecmp((const char*)(a), (const char*)(b)))
#define StrNew(s)        holycc_strdup((const char*)(s))
#define IsAlpha(c)       isalpha((unsigned char)(c))
#define IsDigit(c)       isdigit((unsigned char)(c))
#define IsAlnum(c)       isalnum((unsigned char)(c))
#define IsSpace(c)       isspace((unsigned char)(c))
#define IsUpper(c)       isupper((unsigned char)(c))
#define IsLower(c)       islower((unsigned char)(c))

/* -- time / sound / randomness extras -- */
static inline F64 holycc_ts(void) {
    struct timespec ts = {0};
    if (clock_gettime(CLOCK_MONOTONIC, &ts) != 0) return 0.0;
    return (F64)ts.tv_sec + (F64)ts.tv_nsec / 1e9;
}
#define tS()             holycc_ts()
static inline void holycc_sleep_ms(I64 milliseconds) {
    while (milliseconds > 0) {
        I64 chunk = milliseconds > INT64_C(86400000) ? INT64_C(86400000) : milliseconds;
        struct timespec req = { (time_t)(chunk / 1000), (long)((chunk % 1000) * 1000000) };
        int result;
        do { result = nanosleep(&req, &req); } while (result != 0 && errno == EINTR);
        if (result != 0) return;
        milliseconds -= chunk;
    }
}
#define Sleep(ms)        holycc_sleep_ms((I64)(ms))
#define Beep()           (putchar('\a'), fflush(stdout))
#define Rand()           ((F64)rand() / ((F64)RAND_MAX + 1.0))

/* -- the oracle: a random word, in the spirit of TempleOS's GodWord -- */
static inline const char *holycc_god_word(void) {
    static const char *w[] = {"light","water","stone","river","seed","wind","fire","bread",
                              "garden","mountain","song","star","road","dust","dawn","harvest"};
    return w[rand() % (int)(sizeof(w) / sizeof(w[0]))];
}
#define GodWord()        holycc_god_word()

static inline char *holycc_strncpy(char *dst, const char *src, I64 cap) {
    if (!dst || cap <= 0) return dst;
    if (!src) { dst[0] = 0; return dst; }
    strncpy(dst, src, (size_t)cap - 1);
    dst[cap - 1] = 0;
    return dst;
}

static inline I64 holycc_file_size(const char *path) {
    FILE *f = fopen(path, "rb");
    if (!f) return -1;
    fseek(f, 0, SEEK_END);
    long sz = ftell(f);
    fclose(f);
    return (I64)sz;
}
static inline I64 holycc_file_exists(const char *path) {
    FILE *f = fopen(path, "rb");
    if (!f) return 0;
    fclose(f);
    return 1;
}


/* -- checked allocation and portable string helpers -- */
static inline void *holycc_alloc_array(size_t count, size_t size, int clear) {
    if (size != 0 && count > SIZE_MAX / size) return NULL;
    size_t bytes = count * size;
    return clear ? calloc(count, size) : malloc(bytes);
}

static inline void *holycc_realloc_array(void *ptr, size_t count, size_t size) {
    if (size != 0 && count > SIZE_MAX / size) return NULL;
    return realloc(ptr, count * size);
}

static inline char *holycc_strdup(const char *src) {
    if (!src) return NULL;
    size_t n = strlen(src) + 1;
    char *copy = (char *)malloc(n);
    if (copy) memcpy(copy, src, n);
    return copy;
}

/* -- 4.0 string, byte-buffer and bit utilities -- */
static inline I64 holycc_str_starts_with(const char *s, const char *prefix) {
    if (!s || !prefix) return 0;
    size_t n = strlen(prefix);
    return strncmp(s, prefix, n) == 0;
}
static inline I64 holycc_str_ends_with(const char *s, const char *suffix) {
    if (!s || !suffix) return 0;
    size_t a = strlen(s), b = strlen(suffix);
    return b <= a && memcmp(s + a - b, suffix, b) == 0;
}
static inline char *holycc_str_trim(char *s) {
    if (!s) return NULL;
    char *start = s;
    while (*start && isspace((unsigned char)*start)) ++start;
    char *end = start + strlen(start);
    while (end > start && isspace((unsigned char)end[-1])) --end;
    size_t n = (size_t)(end - start);
    if (start != s) memmove(s, start, n);
    s[n] = '\0';
    return s;
}
static inline U64 holycc_str_hash(const char *s) {
    /* 64-bit FNV-1a; deterministic across platforms and process runs. */
    U64 h = UINT64_C(14695981039346656037);
    if (!s) return h;
    while (*s) { h ^= (U8)*s++; h *= UINT64_C(1099511628211); }
    return h;
}
static inline char *holycc_str_replace(const char *src, const char *needle, const char *replacement) {
    if (!src || !needle || !replacement || !*needle) return NULL;
    size_t nlen = strlen(needle), rlen = strlen(replacement), count = 0;
    const char *p = src;
    while ((p = strstr(p, needle)) != NULL) { ++count; p += nlen; }
    size_t slen = strlen(src);
    if (count && rlen > nlen && count > (SIZE_MAX - slen - 1) / (rlen - nlen)) return NULL;
    size_t out_len;
    if (rlen >= nlen) out_len = slen + count * (rlen - nlen);
    else out_len = slen - count * (nlen - rlen);
    if (out_len == SIZE_MAX) return NULL;
    char *out = (char*)malloc(out_len + 1);
    if (!out) return NULL;
    const char *in = src; char *dst = out;
    while ((p = strstr(in, needle)) != NULL) {
        size_t chunk = (size_t)(p - in);
        memcpy(dst, in, chunk); dst += chunk;
        memcpy(dst, replacement, rlen); dst += rlen;
        in = p + nlen;
    }
    strcpy(dst, in);
    return out;
}
static inline I64 holycc_file_read_all(FILE *f, void **out_data) {
    if (!f || !out_data) return -1;
    *out_data = NULL;
    if (fseek(f, 0, SEEK_END) != 0) return -1;
    long end = ftell(f);
    if (end < 0 || fseek(f, 0, SEEK_SET) != 0) return -1;
    if ((unsigned long)end > (unsigned long)SIZE_MAX - 1) return -1;
    size_t n = (size_t)end;
    unsigned char *buf = (unsigned char*)malloc(n + 1);
    if (!buf) return -1;
    size_t got = fread(buf, 1, n, f);
    if (got != n && ferror(f)) { free(buf); return -1; }
    buf[got] = 0;
    *out_data = buf;
    return (I64)got;
}
static inline I64 holycc_file_write_all(FILE *f, const void *data, I64 size) {
    if (!f || (!data && size != 0) || size < 0) return -1;
    size_t n = (size_t)size;
    if ((I64)n != size) return -1;
    size_t done = 0;
    while (done < n) {
        size_t wrote = fwrite((const unsigned char*)data + done, 1, n - done, f);
        if (!wrote) return -1;
        done += wrote;
    }
    return (I64)done;
}
static inline void holycc_mem_swap(void *a, void *b, size_t n) {
    if (!a || !b || a == b || n == 0) return;
    unsigned char *x = (unsigned char*)a, *y = (unsigned char*)b;
    while (n--) { unsigned char t = *x; *x++ = *y; *y++ = t; }
}
static inline U64 holycc_rotl64(U64 x, unsigned int n) {
    n &= 63u; return n ? (x << n) | (x >> (64u - n)) : x;
}
static inline U64 holycc_rotr64(U64 x, unsigned int n) {
    n &= 63u; return n ? (x >> n) | (x << (64u - n)) : x;
}
#define StrStartsWith(s,p) holycc_str_starts_with((const char*)(s),(const char*)(p))
#define StrEndsWith(s,p)   holycc_str_ends_with((const char*)(s),(const char*)(p))
#define StrTrim(s)         holycc_str_trim((char*)(s))
#define StrHash(s)         holycc_str_hash((const char*)(s))
#define StrReplace(s,n,r)  holycc_str_replace((const char*)(s),(const char*)(n),(const char*)(r))
#define FileReadAll(f,p)   holycc_file_read_all((FILE*)(f),(void**)(p)) /* caller Free()s *p */
#define FileWriteAll(f,p,n) holycc_file_write_all((FILE*)(f),(p),(I64)(n))
#define MemSwap(a,b,n)     holycc_mem_swap((a),(b),(size_t)(n))
#define RotL64(x,n)        holycc_rotl64((U64)(x),(unsigned int)(n))
#define RotR64(x,n)        holycc_rotr64((U64)(x),(unsigned int)(n))



/* -- HolyCC 5.0: arenas, byte buffers, checksums, UTF-8 and path helpers -- */
typedef struct HolyCCArenaBlock {
    struct HolyCCArenaBlock *next;
    size_t used, capacity;
    unsigned char data[];
} HolyCCArenaBlock;
typedef struct HolyCCArena {
    HolyCCArenaBlock *head;
    size_t block_size;
} HolyCCArena;
typedef struct HolyCCBuffer {
    unsigned char *data;
    size_t len, capacity;
} HolyCCBuffer;

static inline void holycc_arena_init(HolyCCArena *a, size_t block_size) {
    if (!a) return;
    a->head = NULL;
    a->block_size = block_size < 256 ? 4096 : block_size;
}
static inline void *holycc_arena_alloc(HolyCCArena *a, size_t size, size_t alignment) {
    if (!a || size == 0) return NULL;
    if (alignment == 0) alignment = sizeof(void*);
    if ((alignment & (alignment - 1)) != 0) return NULL;
    HolyCCArenaBlock *b = a->head;
    size_t offset = 0;
    if (b) {
        uintptr_t current = (uintptr_t)(b->data + b->used);
        size_t padding = (size_t)((0u - current) & (uintptr_t)(alignment - 1));
        if (padding > SIZE_MAX - b->used) return NULL;
        offset = b->used + padding;
    }
    if (!b || offset > b->capacity || size > b->capacity - offset) {
        if (size > SIZE_MAX - alignment) return NULL;
        size_t need = size + alignment - 1;
        size_t cap = a->block_size > need ? a->block_size : need;
        if (cap > SIZE_MAX - sizeof(*b)) return NULL;
        b = (HolyCCArenaBlock*)malloc(sizeof(*b) + cap);
        if (!b) return NULL;
        b->next = a->head; b->used = 0; b->capacity = cap; a->head = b;
        uintptr_t base = (uintptr_t)b->data;
        offset = (size_t)((0u - base) & (uintptr_t)(alignment - 1));
    }
    if (offset > b->capacity || size > b->capacity - offset) return NULL;
    void *result = b->data + offset;
    b->used = offset + size;
    return result;
}
static inline void holycc_arena_reset(HolyCCArena *a) {
    if (!a) return;
    HolyCCArenaBlock *b = a->head;
    while (b) { HolyCCArenaBlock *next = b->next; free(b); b = next; }
    a->head = NULL;
}
#define ArenaInit(a, block_size) holycc_arena_init((a), (size_t)(block_size))
#define ArenaAlloc(a, size) holycc_arena_alloc((a), (size_t)(size), sizeof(void*))
#define ArenaAllocAligned(a, size, alignment) holycc_arena_alloc((a), (size_t)(size), (size_t)(alignment))
#define ArenaReset(a) holycc_arena_reset((a))

static inline int holycc_buffer_reserve(HolyCCBuffer *b, size_t extra) {
    if (!b || extra > SIZE_MAX - b->len) return 0;
    size_t required = b->len + extra;
    if (required <= b->capacity) return 1;
    size_t cap = b->capacity ? b->capacity : 64;
    while (cap < required) {
        if (cap > SIZE_MAX / 2) { cap = required; break; }
        cap *= 2;
    }
    void *p = realloc(b->data, cap);
    if (!p) return 0;
    b->data = (unsigned char*)p; b->capacity = cap;
    return 1;
}
static inline int holycc_buffer_append(HolyCCBuffer *b, const void *data, size_t n) {
    if (!b || (!data && n)) return 0;
    size_t source_offset = 0;
    int source_is_internal = 0;
    if (n && b->data && data) {
        uintptr_t base = (uintptr_t)b->data, source = (uintptr_t)data;
        if (source >= base && source - base < b->capacity) {
            source_offset = (size_t)(source - base);
            if (n > b->capacity - source_offset) return 0;
            source_is_internal = 1;
        }
    }
    if (!holycc_buffer_reserve(b, n)) return 0;
    if (n) {
        const void *source = source_is_internal ? b->data + source_offset : data;
        memmove(b->data + b->len, source, n);
    }
    b->len += n; return 1;
}
static inline void holycc_buffer_clear(HolyCCBuffer *b) { if (b) b->len = 0; }
static inline void holycc_buffer_free(HolyCCBuffer *b) {
    if (!b) return;
    free(b->data); b->data = NULL; b->len = b->capacity = 0;
}
#define BufferAppend(b,p,n) holycc_buffer_append((b),(p),(size_t)(n))
#define BufferClear(b) holycc_buffer_clear((b))
#define BufferFree(b) holycc_buffer_free((b))

static inline U32 holycc_crc32(const void *data, size_t n) {
    const U8 *p = (const U8*)data; U32 crc = UINT32_C(0xFFFFFFFF);
    if (!p && n) return 0;
    for (size_t i = 0; i < n; ++i) {
        crc ^= p[i];
        for (unsigned k = 0; k < 8; ++k)
            crc = (crc >> 1) ^ (UINT32_C(0xEDB88320) & (U32)-(I64)(crc & 1));
    }
    return ~crc;
}
#define CRC32(p,n) holycc_crc32((p),(size_t)(n))

static inline I64 holycc_utf8_validate(const U8 *s, size_t n) {
    if (!s && n) return 0;
    size_t i = 0;
    while (i < n) {
        U32 cp; U8 c = s[i++]; unsigned need;
        if (c <= 0x7F) continue;
        if (c >= 0xC2 && c <= 0xDF) { cp = c & 0x1F; need = 1; }
        else if (c >= 0xE0 && c <= 0xEF) { cp = c & 0x0F; need = 2; }
        else if (c >= 0xF0 && c <= 0xF4) { cp = c & 0x07; need = 3; }
        else return 0;
        if (need > n - i) return 0;
        for (unsigned j = 0; j < need; ++j) {
            U8 d = s[i++]; if ((d & 0xC0) != 0x80) return 0;
            cp = (cp << 6) | (d & 0x3F);
        }
        if ((need == 1 && cp < 0x80) || (need == 2 && cp < 0x800) ||
            (need == 3 && cp < 0x10000) || (cp >= 0xD800 && cp <= 0xDFFF) || cp > 0x10FFFF) return 0;
    }
    return 1;
}
#define UTF8Valid(p,n) holycc_utf8_validate((const U8*)(p),(size_t)(n))

static inline const char *holycc_path_extension(const char *path) {
    if (!path) return "";
    const char *base = path, *dot = NULL;
    for (const char *p = path; *p; ++p) {
        if (*p == '/' || *p == '\\') { base = p + 1; dot = NULL; }
        else if (*p == '.') dot = p;
    }
    return dot && dot > base ? dot : "";
}
static inline I64 holycc_path_has_extension(const char *path, const char *ext) {
    const char *got = holycc_path_extension(path);
    if (!ext) return 0;
    if (*ext == '.') return StrICmp(got, ext) == 0;
    if (!*got) return 0;
    return StrICmp(got + 1, ext) == 0;
}
#define PathExtension(p) holycc_path_extension((const char*)(p))
#define PathHasExtension(p,e) holycc_path_has_extension((const char*)(p),(const char*)(e))