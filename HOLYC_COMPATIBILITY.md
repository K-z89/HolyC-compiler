# HolyC compatibility audit and expansion plan

This document distinguishes features implemented by holycc 4.0.0 from features
that exist in the wider HolyC/TempleOS environment but are not implemented here.
The compiler is a portable C99 implementation; it is not a TempleOS emulator.

## Implemented in 3.7.0

- Integer and floating scalar types: `U0`, `U8/U16/U32/U64`, `I0`,
  `I8/I16/I32/I64`, `F64`, and `Bool`.
- Pointers, fixed-size arrays, named `class`/`union` aggregates.
- Functions, prototypes, `extern`, default parameters and forward calls.
- Blocks, local/global declarations, `if`, loops, `switch`, `break`,
  `continue`, and `return`.
- C-like arithmetic, comparisons, logical and bitwise operators,
  compound assignments, pointer/member/index operations, casts, `sizeof`,
  ternaries, increment/decrement, power (`\``), and chained comparisons.
- Bare-format-string print statements, imports, object-like plus fixed/variadic function-like macros and
  conditional `ifdef`/`ifndef` preprocessing.
- C99 output, native linking, object/assembly output, sanitizer flags,
  token/AST dumps, and a bundled runtime with checked array allocation,
  string/memory utilities, character classification and expanded math helpers.

## Research notes and design inspirations

The expansion strategy was informed by the public HolyC language reference and modern compiler projects. HolyC's distinctive behavior—default arguments, bare-string printing, JIT-oriented workflow, and TempleOS-specific runtime assumptions—must remain distinct from optional hosted-platform extensions. The LLVM/Clang model suggests keeping frontend semantics separate from optimization/code generation and exposing optimization remarks; existing HolyC implementations demonstrate practical value in REPL/JIT, LSP, assembler/disassembler and AOT workflows. This release does not claim those larger systems are implemented.

Useful references:
- HolyC reference: https://holyc-lang.com/ and https://www.moderntelepathy.com/labs/templeos/site/docs/holyc/
- LLVM/Clang user guide: https://clang.llvm.org/docs/UsersManual.html
- LLVM optimization remarks: https://llvm.org/docs/Remarks.html
- A modern LLVM-backed HolyC implementation: https://github.com/third-temple/HolyC
- HolyC compiler with JIT/REPL/LSP examples: https://github.com/Jamesbarford/holyc-lang

## Known language gaps

These are not silently emulated. They require explicit parser, AST, semantic,
code-generation and runtime work where applicable.

| Area | Missing or incomplete capability | Suggested implementation |
|---|---|---|
| Preprocessor | `#if` expression evaluation, `#elif`, include guards with canonical file identity and expansion backtraces (stringification `#param` and token pasting `a##b` implemented in 10.8.0) | Add source maps, macro backtraces and conditional-expression parsing |
| Control flow | `goto` and labels | Implemented; labels and gotos are validated within each function and emit C labels |
| Switch | HolyC range cases (`start...end`) | Implemented with a 10,000-value guard |
| Exceptions | Implemented in 10.8.0: `try`/`catch`/`throw(expr)`/`throw;` rethrow, `except_argv` (`I64`) in `catch`, lowered to `setjmp`/`longjmp` with a thread-local handler stack; uncaught throw prints and exits nonzero. Locals modified in `try` and read in `catch` may be stale (setjmp rule) | — |
| Aggregates | Single class inheritance implemented: `class Child : Parent { ... };` — parent fields are flattened first (prefix layout), so `child.parent_field` works and `Child *` is layout-compatible with `Parent *`. Cycles, unknown/union parents, union inheritance and inherited-field collisions are rejected. No methods, virtual dispatch or multiple inheritance | Richer aggregate semantics if ever needed |
| Concurrency | `Spawn(Func, arg)`/`Spawn(&Func, arg)` + `Wait(handle)` implemented in 10.8.0 on pthreads (target: zero or one non-`F64` parameter); `lock { ... }` / `lock stmt;` implemented on one global recursive pthread mutex — `break`/`continue`/`return`/`goto`/`throw` crossing a `lock` release it. TempleOS tasking primitives beyond this remain missing | — |
| Assembly | `asm { "nop" ... }` / `asm("nop");` implemented as GNU inline-asm passthrough (`__asm__ volatile`) on x86_64/aarch64, no-op elsewhere. String literals only: no operands, constraints, labels or TempleOS assembler syntax — this is not a TempleOS assembler | Target-specific backend if ever needed |
| Runtime | TempleOS graphics, windowing, sound, keyboard and device APIs | Separate portable shim and optional TempleOS-native backend |
| Execution model | Ring-0 operations and immediate JIT-style execution | Out of scope for the portable C99 backend; requires a distinct execution target |
| Type system | Full HolyC-compatible type checking, implicit conversions and diagnostics | Typed AST and explicit conversion rules |
| Diagnostics | Statements carry source lines (used by the debugger instrumentation: `GenOptions::debug` / `compile_to_c_debug` emit `holycc_dbg_var*` snapshots + `holycc_dbg_hit(line)` before each statement); full spans and richer multi-error diagnostics remain | Span-carrying tokens/AST and diagnostic reporter |

## Recommended implementation order

1. **Preprocessor correctness:** `#if`/`#elif`, source maps and recursive expansion backtraces (stringification/pasting done in 10.8.0).
2. **Core language control flow:** remaining HolyC-specific switch and call forms.
3. **Type system:** typed AST, conversion checking, pointer and aggregate rules.
4. **Runtime expansion:** portable string/memory/math/file APIs and deterministic
   tests; keep TempleOS-only APIs behind an explicit platform layer.
5. **Concurrency and target-specific features:** only after defining their
   semantics and backend contracts.

## Compatibility policy

A feature is considered implemented only when it has:
- lexer/parser coverage;
- semantic validation where relevant;
- correct C99 lowering or a documented runtime implementation;
- positive and negative regression tests;
- a working example and documentation.

A name existing in the TempleOS/HolyC ecosystem is not sufficient evidence that
it is safe or meaningful to emulate on a normal hosted operating system.


## Next implementation priorities (not yet implemented)

1. **Language conformance:** function-call statement shorthand and remaining HolyC control-flow forms.
2. **Runtime semantics:** `Spawn`/`Wait` landed in 10.8.0 and `lock` after it, both on POSIX threads. POSIX threads are not identical to TempleOS task semantics and are not presented as such.
3. **Compiler architecture:** introduce a verified typed intermediate representation before adding more optimization passes. Keep source locations through lowering, add pass verification, and support deterministic IR dumps.
4. **Developer experience:** structured diagnostics, JSON build reports, LSP (diagnostics, hover, definition/references), formatter, REPL and debugger integration.
5. **Optimization and targets:** optimization remarks, benchmark suite, profile-guided optimization, then an optional LLVM backend. LLVM/MLIR are inspirations, not drop-in dependencies; the existing C99 backend remains the portable baseline.
6. **Robustness:** parser/preprocessor fuzz targets, property tests, sanitizer CI, cross-compiler CI (GCC/Clang), reproducible builds and explicit ABI tests.

These are roadmap items, not claims about the current implementation. A feature should move to the implemented list only after its semantics are specified, all required compiler stages support it, and regression tests pass.

## Multi-character constants

HolyCC accepts character constants up to eight characters long. It packs each
character's low byte into an `I64`, with the first character in the
least-significant byte (`'ABC'` is `0x434241`). This matches the packing loop
and eight-character limit in TempleOS's
[original lexer](https://github.com/cia-foundation/TempleOS/blob/master/TempleOSCD/Compiler/Lex.HC#L660-L684),
which writes to `k.u8[j]` and then assigns the union to `cur_i64`.

The lexer supports `\0`, `\n`, `\r`, `\t`, `\\`, `\'`, `\"`, the backtick
escape, TempleOS's `\d` dollar escape, and one- or two-digit `\x`/`\X` escapes.
Unknown escapes and empty or unterminated constants are diagnosed; constants
longer than eight characters are rejected rather than truncated.

Single-character constants retain HolyCC's pre-existing Unicode code-point
behavior; multi-character constants follow the original byte packing. This is
a narrow compatibility statement for character constants, not a claim of full
HolyC compatibility.


## Portable runtime extensions in 4.0.0

The embedded C runtime additionally provides `StrStartsWith`, `StrEndsWith`, `StrTrim`, `StrHash` (64-bit FNV-1a, not cryptographic), `StrReplace`, `FileReadAll`, `FileWriteAll`, `MemSwap`, `RotL64`, and `RotR64`. These are library helpers, not TempleOS compatibility claims. `StrReplace` and `FileReadAll` allocate memory owned by the caller; release it with `Free`.
