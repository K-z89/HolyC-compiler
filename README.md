<p align="center">
  <img src="assets/banner.webp" alt="holycc — the HolyC compiler" width="100%">
</p>

<div align="center">

<img src="assets/logo.webp" width="160" alt="holycc mascot">

```
 ╦ ╦╔═╗╦  ╦ ╦╔═╗╔═╗
 ╠═╣║ ║║  ╚╦╝║  ║  
 ╩ ╩╚═╝╩═╝ ╩ ╚═╝╚═╝
```

# ✝️ 𝕳𝖔𝖑𝖞𝕮𝕮 ✝️

### 🕊️ *𝓣𝓱𝓮 𝓗𝓸𝓵𝔂𝓒 𝓬𝓸𝓶𝓹𝓲𝓵𝓮𝓻 𝓯𝓸𝓻 𝓽𝓱𝓮 𝓶𝓸𝓭𝓮𝓻𝓷 𝔀𝓸𝓻𝓵𝓭* 🕊️

**HolyC → C with GNU extensions → native binary. Written in 🦀 Rust. Blessed by 🔥 SSA.**

[![Rust](https://img.shields.io/badge/Rust-1.75%2B-orange?style=for-the-badge&logo=rust&logoColor=white)](https://www.rust-lang.org/)
[![Version](https://img.shields.io/badge/version-11.0.0-blueviolet?style=for-the-badge)](CHANGELOG.md)
[![Backend](https://img.shields.io/badge/backend-GNU_C-00599C?style=for-the-badge&logo=c&logoColor=white)](#-how-it-works)
[![Tests](https://img.shields.io/badge/tests-179%20passing-brightgreen?style=for-the-badge)](#-testing)
[![Tribute](https://img.shields.io/badge/in%20memory%20of-Terry%20A.%20Davis-gold?style=for-the-badge)](#-in-loving-memory-terry-a-davis)

[🚀 Quick start](#-quick-start) ·
[✨ Features](#-supported-language-features) ·
[🧬 SSA optimizer](#-the-ssa-optimizer---ssa-opt) ·
[🛠️ CLI](#%EF%B8%8F-command-line-reference) ·
[🕯️ Terry](#-in-loving-memory-terry-a-davis) ·
[🇮🇷 فارسی](#-نسخه-فارسی)

</div>

---

## 🕯️ In loving memory: Terry A. Davis

> *One programmer. One operating system. One language. A decade of work.*

<p align="center">
  <img src="https://encrypted-tbn0.gstatic.com/images?q=tbn:ANd9GcTlOwQ0gkPlBIfgl7ib1VYU0303Bc2pibrZLvqxK313Nw&s" height="200" alt="Terry A. Davis">
  <img src="https://encrypted-tbn0.gstatic.com/images?q=tbn:ANd9GcR5e1Grjwv3zmCEn4l2iw-H3HkNjlK35DLkaqbuCeQ62A&s=10" height="200" alt="Terry A. Davis">
  <img src="https://encrypted-tbn0.gstatic.com/images?q=tbn:ANd9GcRVWvzptMDs2rqRBySNDfpClUR8yTaTzsJc2niwrS3uPw&s=10" height="200" alt="Terry A. Davis">
</p>

<p align="center"><sub>📷 Photos of Terry A. Davis. Credit: original photographers / sources.</sub></p>

### 🪪 Fast facts

| | |
|---|---|
| 📛 **Full name** | Terrence Andrew Davis |
| 🎂 **Born** | December 15, 1969, West Allis, Wisconsin, USA |
| 🕊️ **Died** | August 11, 2018 (aged 48), The Dalles, Oregon, USA |
| 🎓 **Education** | Arizona State University (B.S. and M.S., electrical engineering) |
| 💼 **Career** | Ticketmaster (1990–1996), then independent work on his own OS; also a YouTuber and outsider artist |
| 🏆 **Known for** | **TempleOS** (public domain) and **HolyC**, both created by him alone |
| 👑 **Nicknames** | "The Smartest Programmer That Has Ever Lived" and "King Terry the Terrible" (names used by his fans) |
| 🌐 **Website** | [templeos.org](https://templeos.org) |

He believed God had commanded him to build TempleOS as the **Third Temple** described in the Bible, and he worked on it like a man with a mission.

**The hard part, told with respect.** In 1996 Terry began experiencing regular manic episodes, some leading to hospitalization. He was first diagnosed with bipolar disorder and later with schizophrenia. In his final year he went through periods of homelessness; fans brought him supplies, but he declined offers of housing. He said in a video that he had deleted most of his content so as not to make the internet dirty, and that he was very ill. He died in August 2018, struck by a train, at the age of 48.

If this story moves you, be kind to the people around you who struggle, and reach out to someone who may be going through something similar. 💛

<details>
<summary><b>📸 More photos of Terry (click to expand)</b></summary>

<p align="center">
  <img src="https://encrypted-tbn0.gstatic.com/images?q=tbn:ANd9GcRZoD7byBB7-uBaaeLfM_BQ6udCJyboRe5Q4kXEQAEJaQ&s=10" height="180" alt="Terry A. Davis">
  <img src="https://encrypted-tbn0.gstatic.com/images?q=tbn:ANd9GcSvEN6I0t4vD33XuLRBJQJPOf2z9RAzwgPJDmsjn7i5IA&s" height="180" alt="Terry A. Davis">
  <img src="https://encrypted-tbn0.gstatic.com/images?q=tbn:ANd9GcQU4e4kAGSGhzIOUnmSm_BnRWCOmeVIvaOQyLc8O5VSpA&s=10" height="180" alt="Terry A. Davis">
  <img src="https://encrypted-tbn0.gstatic.com/images?q=tbn:ANd9GcT3DowiEBGwymE_zYisvTofq_WEYR6Lz8MUU5bQLCCA7g&s=10" height="180" alt="Terry A. Davis">
  <img src="https://encrypted-tbn0.gstatic.com/images?q=tbn:ANd9GcQGHfoSdMmux7wBkGG6pkZ81cMcE1asqZp2yg4q3ayegA&s=10" height="180" alt="Terry A. Davis">
  <img src="https://encrypted-tbn0.gstatic.com/images?q=tbn:ANd9GcQ0ns01HmPcPeIQyNGFznv-BCsUvjmqUEy5mX2-DJd_NQ&s=10" height="180" alt="Terry A. Davis">
  <img src="https://encrypted-tbn0.gstatic.com/images?q=tbn:ANd9GcR5kmuiBQdo5ZPZJRVgwYPqZ1i_X9MqCYJb8hIl-zUNdQ&s=10" height="180" alt="Terry A. Davis">
</p>
<p align="center"><sub>Credit: original photographers / sources.</sub></p>

</details>

**Terrence Andrew "Terry" Davis** (December 15, 1969 – August 11, 2018) was an American electrical engineer and one of the most singular programmers who ever lived. Working **entirely alone** for roughly ten years, he wrote **TempleOS**, a complete 64-bit operating system of about 100,000 lines, with:

- 🧠 **his own compiler, assembler, editor, debugger and kernel**, all written from scratch
- 🎨 **a hypertext document format (DolDoc)** where text, sprites, links and code live together
- 🖥️ **a deliberate 640×480, 16-color display**, a constraint he chose on purpose and embraced
- ⚡ **a single address space, running everything in ring-0**, so that a program was never more than a function call away from the hardware
- 🎮 **games, music, 3D graphics and an oracle-style word generator**, all in the same tiny public-domain codebase
- ✝️ **HolyC**: a language where the shell *is* the compiler. Type a line, and it is compiled and run instantly.

<p align="center">
  <img src="https://encrypted-tbn0.gstatic.com/images?q=tbn:ANd9GcTpiGe8Tnw2pQTQxVnoChCrMYa-LJ-jSf7tNFihUUq-uQ&s" width="480" alt="TempleOS screenshot">
  <br><sub>🖥️ TempleOS: 640×480, 16 colors, all in one.</sub>
</p>

Terry described TempleOS as a work of devotion: he built it as a temple, in the way he understood his faith. He also lived with severe mental illness, and he was often treated unkindly by the internet for it. What the code shows, beyond any doubt, is **extraordinary talent and sincere love for the craft**. Very few people have ever built an entire computing environment from the bootloader to the paint program, by themselves, and made it feel like a place with its own character.

He passed away in August 2018. 🕊️

> 💛 **This project is a tribute.** Every time `holycc` compiles a `.HC` file, it carries a little of Terry's spirit into a world he never got to see: modern machines, modern toolchains, a new generation reading HolyC for the first time. Thank you, Terry, for the weirdest and most wonderful gift in computing history. 🙏
>
> *holycc is an independent project. It is not affiliated with Terry A. Davis, his estate or any TempleOS distribution.*

---

## 🔥 What is holycc?

**holycc** is a compiler for a (large and growing) subset of the **HolyC** language. It parses `.HC` source, checks it, optimizes it, and emits C using GNU C extensions (including statement expressions and `typeof`), then calls a compatible system C compiler (`cc`, `gcc` or `clang`) to produce a **native executable**.

| 🧭 | |
|---|---|
| 🎯 **Goal** | Run HolyC on Linux/Unix, today, with no VM |
| 🦀 **Written in** | Rust (only dependencies: `anyhow`, `clap`) |
| 🧩 **Backend** | GNU C extensions → GCC or Clang |
| 🧪 **Safety net** | 179 tests, differential fuzzing, golden-output examples |
| 🚫 **Not** | A TempleOS emulator, ring-0 runtime or JIT (see [Limitations](#-limitations)) |

### 🏗️ How it works

```
.HC source
   │
   ▼
 ┌──────────────┐   ┌───────┐   ┌────────┐   ┌─────────┐
 │ preprocessor │ → │ lexer │ → │ parser │ → │ imports │
 └──────────────┘   └───────┘   └────────┘   └────┬────┘
                                                  ▼
 ┌─────────────────────┐   ┌────────────┐   ┌───────────┐
 │ semantic validation │ → │ type check │ → │ optimizer │
 └─────────────────────┘   └────────────┘   └─────┬─────┘
                                                  ▼
                       ┌────────────────────────────────┐
                       │ (optional) SSA scalar optimizer│  ← --ssa-opt
                       └───────────────┬────────────────┘
                                       ▼
                         ┌──────────────────────────┐
                         │ C generator → cc/gcc/clang │ → 🎁 native binary
                         └──────────────────────────┘
```

---

## 🚀 Quick start

**Requirements:** 🦀 Rust 1.75+, a C compiler (`cc`, or pass `--cc`), and a Unix-like system (generated code links `libm`).

```sh
# 1. build the compiler
cargo build --release

# 2. compile and run your first holy program
./target/release/holycc examples/hello.HC -o hello --run
```

Write your own:

```c
U0 Banner(U8 *who = "world", I64 times = 2)   // default arguments
{
    I64 i;
    for (i = 0; i < times; i++)
        "Hello, %s!\n", who;                   // bare-string Print
}

I32 main()
{
    I64 x = 5;
    Banner();
    Banner("Terry", 1);
    "2`10 = %d\n", 2`10;                       // the ` power operator
    if (0 < x < 10)                            // chained comparison
        "x is in range\n";
    return 0;
}
```

```text
Hello, world!
Hello, world!
Hello, Terry!
2`10 = 1024
x is in range
```

More examples live in [`examples/`](examples), each with a golden `.expected` output:

```sh
holycc examples/hello-world.HC -o hello-world --run
holycc examples/variables.HC  -o variables  --run
holycc examples/functions.HC  -o functions  --run
holycc examples/loops.HC      -o loops      --run
holycc examples/imports.HC    -I examples/lib -o imports    --run
holycc examples/preprocess.HC -I examples/lib -o preprocess --run
holycc examples/ssa.HC --ssa-opt --ssa-report --run
holycc examples/features.HC --check
```

### Beginner example files

| File | Demonstrates |
| --- | --- |
| [`examples/hello-world.HC`](examples/hello-world.HC) | Minimal Hello World, including Persian text |
| [`examples/variables.HC`](examples/variables.HC) | Integers, floating-point values and strings |
| [`examples/functions.HC`](examples/functions.HC) | Function calls, return values and default arguments |
| [`examples/loops.HC`](examples/loops.HC) | `for` and `while` loops |

---

## 😇 Holy humor (all of this compiles, we checked)

**The holiest "Hello, World" ever written.** It even says it in Persian:

```c
// hello.HC: the holiest program ever written
U0 PrayFor(U8 *who = "the world")
{
    "Hello, %s! 🙏\n", who;
}

I32 main()
{
    PrayFor();
    PrayFor("Terry");
    "سلام دنیا! 🕊️\n";
    "0 segfaults today. Amen.\n";
    return 0;
}
```

```text
Hello, the world! 🙏
Hello, Terry! 🙏
سلام دنیا! 🕊️
0 segfaults today. Amen.
```

**A tiny sermon on the 640×480 covenant:**

```c
I64 Faith(I64 bugs)
{
    return bugs * 0;          // faith multiplies bugs by zero
}

I32 main()
{
    I64 bugs = 1337;
    I64 i;
    for (i = 0; i < 3; i++)
        "Compiling... %d/3 hail marys\n", i + 1;
    "Bugs before prayer: %d\n", bugs;
    bugs = Faith(bugs);
    "Bugs after prayer:  %d\n", bugs;
    "Resolution: %d x %d (16 colors, as the covenant says)\n", 640, 480;
    return 0;
}
```

```text
Compiling... 1/3 hail marys
Compiling... 2/3 hail marys
Compiling... 3/3 hail marys
Bugs before prayer: 1337
Bugs after prayer:  0
Resolution: 640 x 480 (16 colors, as the covenant says)
```

> 😂 Disclaimer: `bugs * 0` is a joke. In real life the optimizer (`--ssa-opt`) will happily fold it, but the compiler cannot fix your logic. Only code review can. 🙏

---

## ✨ Supported language features

| | |
|---|---|
| 🔢 **Types** | `U0`, `U8`–`U64`, `I0`, `I8`–`I64`, `F64`, `Bool`, pointers, fixed-size arrays, `class` (→ `struct`) and `union` |
| 🔀 **Statements** | `if`/`else`, `while`, `do`/`while`, `for`, `switch`/`case`/`default` (C fall-through), `break`, `continue`, `return`, nested blocks with lexical scope |
| 🔟 **Literals** | decimal, `0x` hex, `0b` binary, `0o` octal, digit separators (`1_000`, `0xFF_FF`) in integers and floats |
| ➕ **Expressions** | all C operators and compound assignments, casts, `&`, `*`, `.`, `->`, `[]`, ternary, `sizeof(Type)` and `sizeof(expr)` |
| ✝️ **HolyC-isms** | bare-string statements, default arguments, the `` ` `` power operator, chained comparisons, calling functions before their definition |
| 📦 **Modules** | `import "file.HC";`, searched relative to the importing file, then each `-I` directory; duplicate and cyclic imports are included once |
| 🧵 **Preprocessor** | object-like, function-like and variadic macros (`__VA_ARGS__`), `#undef`, `#ifdef`/`#ifndef`/`#else`/`#endif`, `#include`, `#error`; token-aware, arity-checked, 32-level recursion limit |
| 🛡️ **Validation** | duplicate symbols/fields/parameters/locals, unknown types, repeated `default`, misplaced `break`/`continue`, bad default-argument order, conflicting prototypes, undeclared identifiers |
| 🔍 **Type analysis** | conservative checks for primitives, pointers, arrays, aggregate fields, call arguments and initializers |
| 🧮 **AST optimizer** | constant folding and dead-branch elimination (overflow, division by zero, `MIN / -1` and out-of-range shifts are left for run time) |

### 📚 Runtime library

A HolyC-style standard library, embedded into every generated C file ([`runtime/holycc_runtime.h`](runtime/holycc_runtime.h)):

- 🖨️ **Output:** `Print` (integer conversions widened to 64 bits when the format is a literal)
- 🔤 **Strings:** duplicate, bounded copy, trim, prefix/suffix, `StrReplace`, deterministic FNV-1a `StrHash`
- 💾 **Memory:** overlap-safe moves, swap, equality, overflow-checked array allocation, **arenas** (`ArenaInit`, `ArenaAlloc`, `ArenaReset`) and growable **buffers** (`BufferAppend`, `BufferClear`, `BufferFree`)
- 📁 **Files:** binary I/O, `FileReadAll`, `FileWriteAll`, seek/tell helpers
- 🧮 **Math & bits:** interpolation, `Bt`, `Bts`, `Btr`, `Btc`, `Bsf`, `Bsr`, `BCnt`, `RotL64`, `RotR64`
- ✅ **Misc:** `CRC32`, `UTF8Valid`, path-extension helpers, char classes, random numbers, time, sort/search, assertions

> ⚠️ Ownership rules: `StrReplace` and `FileReadAll` return owned memory; release it with `Free`. `StrHash` and `CRC32` are checksums, **not** cryptographic hashes.

---

## 🧬 The SSA optimizer (`--ssa-opt`)

holycc ships a **scalar SSA core** (pruned SSA via iterated dominance frontiers, with a verifier). With `--ssa-opt`, straight-line runs of `I64` code are lowered into SSA, optimized, and written back as plain HolyC AST:

- 🧊 constant folding (checked, wrapping 64-bit semantics)
- 📋 copy/alias propagation and Phi simplification
- ♻️ local common-subexpression elimination
- 🗑️ iterative dead-code elimination (never removes a potentially trapping `/` or `%`)
- 💪 strength reduction: `x+0`, `x*1`, `x*0`, `x*2^k → x<<k`

A run is **only rewritten when that provably removes work**. Variables whose address is taken, or whose name is declared more than once in a function, are excluded.

```sh
holycc examples/ssa.HC --ssa-opt --ssa-report --run
```

🧪 The output must be identical with and without the optimizer, and every example plus a whole-pipeline differential fuzzer enforce exactly that.

---

## 🛠️ Command-line reference

```sh
holycc <input.HC> [options]
```

| Option | What it does |
| --- | --- |
| `-o, --output <PATH>` | Output path (default: input name without extension) |
| `-r, --run` | ▶️ Run the executable after a successful build |
| `--check` | ✔️ Validate syntax, imports and semantics; produce no output |
| `-I, --include-dir <DIR>` | 📂 Extra import search directory (repeatable) |
| `-O, --opt-level <LEVEL>` | C optimization level: `0` `1` `2` `3` `s` `z` (default `2`) |
| `--ssa-opt` | 🧬 Run the scalar SSA optimizer over straight-line `I64` code |
| `--ssa-report` | 📊 Like `--ssa-opt`, plus a detailed optimizer report |
| `--emit-c-only` | Write the generated C file and stop |
| `--keep-c` | Keep the intermediate `.gen.c` file |
| `--emit-asm`, `--emit-obj` | Produce assembly or an object file |
| `--emit-tokens`, `--emit-ast` | Dump the token stream or AST and stop |
| `--emit-cfg-dot` | 🗺️ Print each function's control-flow graph as Graphviz DOT |
| `--preprocess-only` | Print preprocessed source and stop |
| `--preprocess-output <PATH>` | Write preprocessed source to a file (needs `--preprocess-only`) |
| `--build-report <PATH>` | 🧾 JSON report: version, counts, generated C size |
| `--cache` | ⚡ Skip the C compiler when generated C and flags are unchanged |
| `--cc <CC>` | C compiler to use (default `cc`) |
| `--debug` | 🐞 Include debug symbols |
| `--sanitize <LIST>` | 🧯 `address`, `undefined`, `leak`, `thread` (comma-separated) |
| `--link-lib <NAME>` | Link an extra library (repeatable) |
| `--cc-arg <ARG>` | Forward an argument to the C compiler (repeatable) |
| `-q, --quiet` | Hide the banner and stage timings |

Errors are reported as a single `error:` line with a source line where available.

### 📦 Use it as a library

```rust
let c_source = holyc_compiler::compile_file_to_c(path, &include_dirs)?;
```

`compile_to_c(source)` compiles a single self-contained source string. The crate also exposes `cfg::ControlFlowGraph` (reachability, dominators, post-dominators, dominance frontiers) and the `ssa` module.

---

## 🚧 Limitations

holycc targets GCC/Clang-compatible C output, not a TempleOS clone.

- ❌ Not supported: virtual dispatch/methods, multiple inheritance, asm operands/constraints
- 🛕 **New in 11.0.0: the little temple** — the editor grew a **640×480, 16-color Temple Screen** (`GrClear`/`GrPlot`/`GrLine`/`GrRect`/`GrCircle`/`GrText`), **music** (`Play("C4 E4 G4")`, `Beep`), the **Oracle** (`GodWords(n)` 🔮), **DolDoc** documents with live preview, sprites and runnable code blocks, a **visual debugger** (breakpoints, step, variables), minimap, code folding, symbol panel and share-by-link. The language gained **class inheritance** (`class Child : Parent`), **`lock`** blocks and **inline `asm`**. Graphics/music are silent no-ops outside the editor, so terminal programs stay clean.

- 🫧 **New in 10.9.0: `holycc editor`** — a Liquid Glass web editor **embedded in the compiler binary itself** (compiler + editor in one home, like Terry intended ✝️). Syntax highlighting, autocomplete + snippets, multi-tab buffers, 5 themes, find/replace, examples gallery, live diagnostics from the real pipeline, and a ▶ Run button that compiles and executes your HolyC through holycc itself. Localhost-only, zero extra dependencies.

- ✅ New in 10.8.0: `try`/`catch`/`throw` (the thrown value is `except_argv`, an `I64`, inside `catch`; bare `throw;` rethrows; an uncaught throw prints the value and exits nonzero), `Spawn(Func, arg)` / `Spawn(&Func, arg)` on a new thread with `Wait(handle)` to join, paren-less calls (`Foo;`), macro stringification (`#param`) and token pasting (`a##b`), and an interactive shell via `holycc repl`
- ⚠️ Exceptions lower to `setjmp`/`longjmp`: a non-`volatile` local modified inside `try` and read in `catch` may hold a stale value — pass data through `except_argv`, globals or the heap. `Spawn` targets take at most one `I64`-sized argument
- ✅ Supported with limits: `goto` and labels; `switch` ranges (`start...end`, up to 10,000 values); multi-character constants (up to 8 characters)
- 🏛️ Ring-0 execution and a compile-and-run-immediately JIT shell are out of scope (graphics/DolDoc/oracle live in the editor instead 🛕)
- 🔎 The generated code uses GNU C extensions and C11 features; use GCC or Clang in a compatible mode, not a strict ISO C99 compiler
- 🔎 Type checking is **conservative**: it covers only what the AST represents reliably; the C compiler remains the final judge
- 🔁 The chained-comparison operator evaluates the middle operand twice. Avoid side effects there.

Full feature audit: [HOLYC_COMPATIBILITY.md](HOLYC_COMPATIBILITY.md).

---

## 🧪 Testing

```sh
cargo test --all-targets
```

| Suite | What it proves |
| --- | --- |
| 🧱 unit tests | lexer, preprocessor, parser, semantic, optimizer, CFG, SSA |
| 🎬 `tests/e2e.rs` | every `examples/NAME.HC` compiled, run and diffed against `NAME.expected`, **with and without** `--ssa-opt` |
| 🎲 `tests/frontend_fuzz.rs` | mutation fuzzing of the frontend |
| 🧬 `tests/ssa_fuzz.rs` | whole-pipeline differential fuzzing of the SSA optimizer |
| 🔬 `tests/typecheck_cases.rs` | type analysis regression cases |
| 🔗 `tests/version_sync.rs` | version consistency |

CI also runs `cargo fmt --check`, `cargo clippy -D warnings`, a release build, benchmarks compilation, extended fuzzing and the Go workbench tests.

---

## 🗂️ Repository layout

```
src/
  lexer.rs       📝 source text → tokens
  preprocess.rs  🧵 directives and macro substitution
  parser.rs      🌳 tokens → AST
  ast.rs         📐 AST definitions (ExprKind / StmtKind)
  imports.rs     📦 import resolution
  semantic.rs    🛡️ semantic validation
  typecheck.rs   🔍 conservative type analysis
  optimize.rs    🧮 constant folding, dead-branch elimination
  cfg.rs         🗺️ control-flow graph and dominance analyses
  ssa.rs         🧬 scalar SSA construction + optimization core
  ssa_opt.rs     🌉 bridge from the AST to the SSA optimizer
  codegen.rs     🏭 AST → GNU-compatible C
  runtime.rs     📚 embeds the runtime header
  lib.rs / main.rs   library entry points / CLI
runtime/         C runtime header and smoke test
examples/        sample programs with golden outputs
tests/           integration, fuzz and e2e tests
tools/ studio/ scripts/   🧰 optional companion tools
```

### 🧰 Optional companion tools

Not needed to build or use the compiler:

- 🐹 **`holyccx` (Go workbench)**: `make workbench`. Offers `check`, `repl`, an **LSP server** (`holyccx lsp`), LLVM IR emission through Clang, `jit` via `lli`, `debug` via LLDB/GDB, a small local package manager (`pkg init/add/lock/verify/build`) and `bench`.
- 🐍 **Python / Ruby / Perl / PHP / Java / TypeScript / SQL / Bash** helpers for validation, metrics and inspection (see the `Makefile`).

---

## 📜 Version history

Every release, in detail: [CHANGELOG.md](CHANGELOG.md).

---

<div align="center">

### ✝️ *Built with devotion, in honor of a man who built a whole temple alone.* ✝️

**Rest in peace, Terry.** 🕊️💛

⭐ If holycc made you smile, star the repo and write something holy. ⭐

</div>

---

<div id="-نسخه-فارسی"></div>

<div dir="rtl" align="right">

# 🇮🇷 نسخه‌ی فارسی

<p align="center">
  <img src="assets/banner.webp" alt="holycc — the HolyC compiler" width="100%">
</p>

<div align="center">

<img src="assets/logo.webp" width="160" alt="holycc mascot">

### ✝️ 𝕳𝖔𝖑𝖞𝕮𝕮 ✝️
**کامپایلر مقدس HolyC، نوشته‌شده با 🦀 راست**

</div>

## 🕯️ به یاد تری دیویس (Terry A. Davis)

> *یک برنامه‌نویس. یک سیستم‌عامل. یک زبان. ده سال کار.*

<p align="center">
  <img src="https://encrypted-tbn0.gstatic.com/images?q=tbn:ANd9GcTlOwQ0gkPlBIfgl7ib1VYU0303Bc2pibrZLvqxK313Nw&s" height="200" alt="Terry A. Davis">
  <img src="https://encrypted-tbn0.gstatic.com/images?q=tbn:ANd9GcR5e1Grjwv3zmCEn4l2iw-H3HkNjlK35DLkaqbuCeQ62A&s=10" height="200" alt="Terry A. Davis">
  <img src="https://encrypted-tbn0.gstatic.com/images?q=tbn:ANd9GcRVWvzptMDs2rqRBySNDfpClUR8yTaTzsJc2niwrS3uPw&s=10" height="200" alt="Terry A. Davis">
</p>

<p align="center"><sub>📷 عکس‌های تری دیویس. اعتبار: عکاسان و منابع اصلی.</sub></p>

### 🪪 اطلاعات سریع

| | |
|---|---|
| 📛 **نام کامل** | ترنس اندرو دیویس (Terrence Andrew Davis) |
| 🎂 **تولد** | ۱۵ دسامبر ۱۹۶۹، وست‌آلیس، ویسکانسین، آمریکا |
| 🕊️ **درگذشت** | ۱۱ اوت ۲۰۱۸ (۴۸ ساله)، دالز، اورگن، آمریکا |
| 🎓 **تحصیلات** | دانشگاه ایالتی آریزونا (کارشناسی و کارشناسی ارشد مهندسی برق) |
| 💼 **کار** | تیکت‌مستر (۱۹۹۰ تا ۱۹۹۶)، سپس کار مستقل روی سیستم‌عامل خودش؛ یوتیوبر و هنرمند «outsider» |
| 🏆 **شناخته‌شده برای** | **TempleOS** (دامنه‌ی عمومی) و **HolyC**، هر دو ساخته‌ی تنهایی خودش |
| 👑 **لقب‌ها** | «باهوش‌ترین برنامه‌نویسی که تا حالا زندگی کرده» و «شاه تری مخوف» (لقب‌هایی که طرفدارانش به او دادند) |
| 🌐 **وب‌سایت** | [templeos.org](https://templeos.org) |

او باور داشت خدا به او دستور داده TempleOS را به‌عنوان **معبد سوم** که در کتاب مقدس آمده بسازد، و مثل کسی که مأموریتی دارد روی آن کار کرد.

**بخش سخت ماجرا، با احترام.** در سال ۱۹۹۶ تری دچار دوره‌های مانیای منظم شد و گاهی بستری شد. ابتدا تشخیص اختلال دوقطبی داده شد و بعد اسکیزوفرنی. در سال آخر زندگی دوره‌هایی بی‌خانمان بود؛ طرفدارانش برایش وسایل می‌بردند، اما پیشنهاد خانه را نپذیرفت. در ویدیویی گفت بیشتر محتوایش را پاک کرده تا اینترنت را «کثیف» نکند و خیلی بیمار است. او در اوت ۲۰۱۸ بر اثر برخورد با قطار، در ۴۸ سالگی درگذشت.

اگر این داستان شما را متأثر کرد، با اطرافیانی که با مشکلات روانی دست‌وپنجه نرم می‌کنند مهربان باشید و به کسانی که ممکن است شرایط مشابهی داشته باشند سر بزنید. 💛

<details>
<summary><b>📸 عکس‌های بیشتر از تری (برای باز شدن کلیک کنید)</b></summary>

<p align="center">
  <img src="https://encrypted-tbn0.gstatic.com/images?q=tbn:ANd9GcRZoD7byBB7-uBaaeLfM_BQ6udCJyboRe5Q4kXEQAEJaQ&s=10" height="180" alt="Terry A. Davis">
  <img src="https://encrypted-tbn0.gstatic.com/images?q=tbn:ANd9GcSvEN6I0t4vD33XuLRBJQJPOf2z9RAzwgPJDmsjn7i5IA&s" height="180" alt="Terry A. Davis">
  <img src="https://encrypted-tbn0.gstatic.com/images?q=tbn:ANd9GcQU4e4kAGSGhzIOUnmSm_BnRWCOmeVIvaOQyLc8O5VSpA&s=10" height="180" alt="Terry A. Davis">
  <img src="https://encrypted-tbn0.gstatic.com/images?q=tbn:ANd9GcT3DowiEBGwymE_zYisvTofq_WEYR6Lz8MUU5bQLCCA7g&s=10" height="180" alt="Terry A. Davis">
  <img src="https://encrypted-tbn0.gstatic.com/images?q=tbn:ANd9GcQGHfoSdMmux7wBkGG6pkZ81cMcE1asqZp2yg4q3ayegA&s=10" height="180" alt="Terry A. Davis">
  <img src="https://encrypted-tbn0.gstatic.com/images?q=tbn:ANd9GcQ0ns01HmPcPeIQyNGFznv-BCsUvjmqUEy5mX2-DJd_NQ&s=10" height="180" alt="Terry A. Davis">
  <img src="https://encrypted-tbn0.gstatic.com/images?q=tbn:ANd9GcR5kmuiBQdo5ZPZJRVgwYPqZ1i_X9MqCYJb8hIl-zUNdQ&s=10" height="180" alt="Terry A. Davis">
</p>
<p align="center"><sub>اعتبار: عکاسان و منابع اصلی.</sub></p>

</details>

**ترنس اندرو «تری» دیویس** (۱۵ دسامبر ۱۹۶۹ – ۱۱ اوت ۲۰۱۸) مهندس برق آمریکایی و یکی از منحصربه‌فردترین برنامه‌نویس‌های تاریخ بود. او حدود **ده سال تنهایی** کار کرد و **TempleOS** را ساخت: یک سیستم‌عامل ۶۴ بیتی با حدود ۱۰۰ هزار خط کد، شامل:

- 🧠 **کامپایلر، اسمبلر، ویرایشگر، دیباگر و هسته‌ی مخصوص خودش** که همه را از صفر نوشت
- 🎨 **فرمت اسناد فراپیوند DolDoc** که متن، تصویر، لینک و کد در آن کنار هم زندگی می‌کنند
- 🖥️ **نمایشگر ۶۴۰×۴۸۰ با ۱۶ رنگ**، محدودیتی که عمداً انتخابش کرد و دوستش داشت
- ⚡ **یک فضای آدرس واحد و اجرای همه‌چیز در ring-0**، یعنی هر برنامه فقط یک فراخوانی تابع با سخت‌افزار فاصله دارد
- 🎮 **بازی، موسیقی، گرافیک سه‌بعدی** و حتی یک مولد کلمه به سبک «غیب‌گو»، همه در یک کد کوچک و عمومی (public domain)
- ✝️ **HolyC**: زبانی که در آن خودِ شل همان کامپایلر است. یک خط بنویس، همان لحظه کامپایل و اجرا می‌شود.

<p align="center">
  <img src="https://encrypted-tbn0.gstatic.com/images?q=tbn:ANd9GcTpiGe8Tnw2pQTQxVnoChCrMYa-LJ-jSf7tNFihUUq-uQ&s" width="480" alt="TempleOS screenshot">
  <br><sub>🖥️ ‏TempleOS: ۶۴۰×۴۸۰، ۱۶ رنگ، همه‌چیز در یکی.</sub>
</p>

تری TempleOS را مثل یک اثر ایمانی می‌دید و آن را به‌عنوان «معبد» ساخت. او با بیماری روانی شدید هم زندگی می‌کرد و اینترنت اغلب با او بی‌مهربانی کرد. اما چیزی که کدهایش بدون هیچ تردیدی نشان می‌دهند، **استعداد خارق‌العاده و عشق صادقانه به این حرفه** است. خیلی کم‌ها توانسته‌اند یک محیط محاسباتی کامل را، از بوت‌لودر تا برنامه‌ی نقاشی، به تنهایی بسازند و به آن شخصیت بدهند.

او در اوت ۲۰۱۸ از دنیا رفت. 🕊️

> 💛 **این پروژه یک ادای احترام است.** هر بار که `holycc` یک فایل `.HC` را کامپایل می‌کند، کمی از روح تری را به دنیایی می‌برد که او هرگز ندید: ماشین‌های امروزی، ابزارهای امروزی، و نسلی که برای اولین بار HolyC می‌خواند. ممنون تری، برای عجیب‌ترین و دوست‌داشتنی‌ترین هدیه‌ی تاریخ کامپیوتر. 🙏
>
> *holycc یک پروژه‌ی مستقل است و هیچ ارتباطی با تری دیویس، وراث او یا نسخه‌های TempleOS ندارد.*

## 🔥 holycc چیست؟

**holycc** کامپایلری برای بخش بزرگی از زبان **HolyC** است. کد `.HC` را می‌خواند، بررسی و بهینه می‌کند و کد C سازگار با افزونه‌های GNU تولید می‌کند. بعد کامپایلر C سیستم شما (`cc`، `gcc` یا `clang`) را صدا می‌زند تا **فایل اجرایی بومی** بسازد.

- 🎯 **هدف:** اجرای HolyC روی لینوکس و یونیکس، همین امروز، بدون ماشین مجازی
- 🦀 **زبان پیاده‌سازی:** Rust (فقط دو وابستگی: `anyhow` و `clap`)
- 🧪 **شبکه‌ی ایمنی:** ۱۰۸ تست، فاز مقایسه‌ای (differential fuzzing) و مثال‌هایی با خروجی طلایی
- 🚫 **چیزی که نیست:** شبیه‌ساز TempleOS، اجرای ring-0 یا JIT

### 🏗️ خط لوله‌ی کامپایل

```text
کد HolyC ← پیش‌پردازنده ← لکسر ← پارسر ← حل import
  ← اعتبارسنجی معنایی ← بررسی نوع ← بهینه‌ساز AST
  ← (اختیاری) بهینه‌ساز SSA  [--ssa-opt]
  ← تولید C سازگار با GNU ← cc/gcc ← 🎁 فایل اجرایی
```

## 🚀 شروع سریع

**پیش‌نیازها:** 🦀 Rust نسخه‌ی ۱.۷۵ یا بالاتر، یک کامپایلر C (`cc` یا با `--cc`)، و سیستمی شبیه یونیکس.

```sh
# ۱. ساخت کامپایلر
cargo build --release

# ۲. کامپایل و اجرای اولین برنامه‌ی مقدس
./target/release/holycc examples/hello.HC -o hello --run
```

مثال‌های کوچک برای شروع یادگیری در پوشه‌ی [`examples/`](examples) قرار دارند:

```sh
holycc examples/hello-world.HC -o hello-world --run
holycc examples/variables.HC  -o variables  --run
holycc examples/functions.HC  -o functions  --run
holycc examples/loops.HC      -o loops      --run
```

| فایل | موضوع |
| --- | --- |
| [`examples/hello-world.HC`](examples/hello-world.HC) | کوچک‌ترین برنامه و چاپ «سلام دنیا» |
| [`examples/variables.HC`](examples/variables.HC) | متغیرهای عددی و رشته |
| [`examples/functions.HC`](examples/functions.HC) | تابع، مقدار بازگشتی و آرگومان پیش‌فرض |
| [`examples/loops.HC`](examples/loops.HC) | حلقه‌های `for` و `while` |

و این هم مقدس‌ترین «سلام دنیا»ی تاریخ (واقعاً کامپایل می‌شود 😇):

```c
// hello.HC: the holiest program ever written
U0 PrayFor(U8 *who = "the world")
{
    "Hello, %s! 🙏\n", who;
}

I32 main()
{
    PrayFor();
    PrayFor("Terry");
    "سلام دنیا! 🕊️\n";
    "0 segfaults today. Amen.\n";
    return 0;
}
```

و یک موعظه‌ی کوتاه درباره‌ی پیمان ۶۴۰×۴۸۰:

```c
I64 Faith(I64 bugs)
{
    return bugs * 0;          // ایمان، باگ‌ها را در صفر ضرب می‌کند
}

I32 main()
{
    I64 bugs = 1337;
    "Bugs before prayer: %d\n", bugs;
    bugs = Faith(bugs);
    "Bugs after prayer:  %d\n", bugs;
    return 0;
}
```

> 😂 توجه: `bugs * 0` فقط شوخی است. بهینه‌ساز (`--ssa-opt`) آن را با کمال میل ساده می‌کند، اما منطق اشتباه شما را درست نمی‌کند. فقط code review این کار را می‌کند. 🙏

## ✨ قابلیت‌های زبان

- 🔢 **نوع‌ها:** `U0`، `U8` تا `U64`، `I0`، `I8` تا `I64`، `F64`، `Bool`، اشاره‌گر، آرایه‌ی ثابت، `class` (به `struct` تبدیل می‌شود) و `union`
- 🔀 **دستورها:** `if/else`، `while`، `do/while`، `for`، `switch` (با fall-through مثل C)، `break`، `continue`، `return` و بلوک‌های تودرتو
- 🔟 **ثابت‌های عددی:** دهدهی، `0x`، `0b`، `0o` و جداکننده‌ی ارقام (`1_000`)
- ✝️ **ویژگی‌های مخصوص HolyC:** رشته‌ی خالی به‌جای `Print`، آرگومان پیش‌فرض، عملگر توان `` ` ``، مقایسه‌ی زنجیره‌ای (`0 < x < 10`) و صدا زدن تابع پیش از تعریف
- 📦 **ماژول:** `import "file.HC";` با جست‌وجو در پوشه‌ی فایل و مسیرهای `-I`
- 🧵 **پیش‌پردازنده:** ماکروهای ساده، تابع‌مانند و متغیرآرگومان، `#ifdef`، `#include`، `#error` و غیره
- 🛡️ **اعتبارسنجی:** نام تکراری، نوع ناشناخته، `break` بیجا، ترتیب نادرست آرگومان پیش‌فرض، شناسه‌ی تعریف‌نشده و موارد دیگر
- 🔍 **تحلیل نوع:** محافظه‌کارانه، فقط برای چیزهایی که AST با اطمینان نمایندگی می‌کند
- 📚 **کتابخانه‌ی زمان اجرا:** `Print`، رشته‌ها، حافظه، arena، بافر، فایل، بیت‌ها (`Bt`, `Bts`, `RotL64` و ...)، `CRC32`، `UTF8Valid` و بیشتر

## 🧬 بهینه‌ساز SSA ‏(`--ssa-opt`)

با این گزینه، بخش‌های خطی کد `I64` به SSA تبدیل، بهینه و دوباره به AST تبدیل می‌شوند: ثابت‌برداری، انتشار کپی، حذف عبارت‌های تکراری، حذف کد مرده (بدون حذف `/` و `%` که ممکن است trap کنند) و کاهش قدرت عملگرها (مثل `x*8 → x<<3`). تغییر فقط وقتی اعمال می‌شود که **ثابت شود کار کمتری انجام می‌شود**. خروجی برنامه همیشه باید با و بدون بهینه‌ساز **دقیقاً یکی** باشد، و تست‌ها همین را اجبار می‌کنند.

```sh
holycc examples/ssa.HC --ssa-opt --ssa-report --run
```

## 🛠️ گزینه‌های خط فرمان

| گزینه | کار |
| --- | --- |
| `-o, --output` | مسیر خروجی |
| `-r, --run` | ▶️ اجرا بعد از ساخت |
| `--check` | ✔️ فقط بررسی، بدون خروجی |
| `-I, --include-dir` | 📂 مسیر اضافه برای import |
| `-O, --opt-level` | سطح بهینه‌سازی C ‏(`0 1 2 3 s z`) |
| `--ssa-opt` / `--ssa-report` | 🧬 بهینه‌ساز SSA / گزارش کامل آن |
| `--emit-c-only` / `--keep-c` | فقط C تولید کن / فایل C را نگه دار |
| `--emit-asm` / `--emit-obj` | اسمبلی / فایل شیء |
| `--emit-tokens` / `--emit-ast` / `--emit-cfg-dot` | نمایش توکن‌ها / درخت / گراف جریان کنترل |
| `--preprocess-only` | فقط پیش‌پردازش |
| `--build-report <PATH>` | 🧾 گزارش JSON از ساخت |
| `--cache` | ⚡ اگر چیزی عوض نشده، کامپایلر C را صدا نزن |
| `--cc`, `--cc-arg`, `--link-lib` | کنترل کامپایلر و لینک |
| `--debug`, `--sanitize` | 🐞 نماد دیباگ و sanitizer |
| `-q, --quiet` | بدون بنر |

## 🚧 محدودیت‌ها

- ❌ پشتیبانی نمی‌شود: صدا زدن تابع بدون پرانتز (`Foo;`)، `try/catch/throw`، وراثت کلاس، `lock`، `Spawn`، `asm {}` درون‌خطی، و رشته‌سازی (`#`) و چسباندن توکن‌ها (`##`) در ماکرو
- ✅ با محدودیت پشتیبانی می‌شود: `goto` و برچسب‌ها؛ بازه‌های `switch` به‌شکل (`start...end`) تا ۱۰٬۰۰۰ مقدار؛ ثابت‌های چندکاراکتری تا ۸ نویسه
- 🏛️ امکانات ویژه‌ی TempleOS (گرافیک، ring-0، شل JIT) خارج از هدف این پروژه است
- 🔎 کد تولیدشده از قابلیت‌های GNU C و C11 استفاده می‌کند؛ کامپایلر GCC یا Clang در حالت سازگار لازم است و کامپایلر strict ISO C99 پشتیبانی نمی‌شود
- 🔎 بررسی نوع **محافظه‌کارانه** است و فقط ساختارهایی را پوشش می‌دهد که AST با اطمینان نمایش می‌دهد؛ کامپایلر C بررسی نهایی را انجام می‌دهد
- 🔁 در مقایسه‌ی زنجیره‌ای، عملوند وسط دو بار ارزیابی می‌شود. اثر جانبی در آن نگذارید.

## 🧪 تست

```sh
cargo test --all-targets
```

شامل تست واحد، تست انتها‌به‌انتها (هر مثال با و بدون `--ssa-opt`)، فاز فرانت‌اند، فاز مقایسه‌ای SSA و تست‌های بررسی نوع. CI هم `fmt` و `clippy -D warnings` و بیلد release را اجرا می‌کند.

<div align="center">

### ✝️ *با ارادت ساخته شد، به احترام مردی که تنهایی یک معبد کامل ساخت.* ✝️

**روحت شاد، تری.** 🕊️💛

⭐ اگر holycc لبخندی روی لبتان آورد، به مخزن ستاره بدهید و چیزی مقدس بنویسید. ⭐

</div>

</div>
