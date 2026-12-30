## Unreleased

## 11.0.0 — the little temple: DolDoc, graphics, oracle, music, debugger

- Language: class inheritance (`class Child : Parent`, flattened prefix
  layout, cycle/collision validation), `lock { ... }` and prefix `lock`
  (global recursive mutex, released on break/continue/return/goto/throw),
  inline `asm { "..." }` / `asm("...")` (GNU passthrough, arch-guarded).
- Runtime: TempleOS graphics (`GrClear/GrPlot/GrLine/GrRect/GrCircle/GrText`,
  16 color constants), `Play("C4 E4 G4")` music, `Beep(freq, ms)`, and the
  Oracle (`GodWord()` / `GodWords(n)`, ~256-word list). Graphics/music emit
  an OSC protocol only under the editor (`HOLYCC_EDITOR`) and are silent
  no-ops in a terminal.
- Editor: 640×480 16-color Temple Screen canvas (save PNG), WebAudio music
  playback, Oracle button, DolDoc (.DD) split preview with sprites and
  runnable HolyC blocks, visual debugger (gutter breakpoints, step/continue,
  live variables via compiler instrumentation), minimap, code folding,
  symbol panel, share-by-link.
- Debugger backend: `GenOptions.debug` + `compile_to_c_debug`, statement
  line tracking, `/api/debug/start|poll|command` sessions.
- 179 tests passing; fmt/clippy clean.

## 10.9.0 — web editor (`holycc editor`)

- Added `holycc editor [--port 7777] [--no-open] [--cc cc]`: the compiler
  binary now serves an embedded Liquid Glass web editor on `127.0.0.1`
  only, so compiler and editor ship as one program. Hand-rolled HTTP/1.1
  + JSON on std threads — no new dependencies.
- Editor API: `GET /` (embedded `editor/index.html`), `GET /api/health`,
  `GET /api/examples` (curated embedded examples), `POST /api/check`
  (frontend + semantic + type diagnostics with line/column) and
  `POST /api/run` (compile through the real pipeline, run with a 5s
  timeout; `-lm` always, `-pthread` when `Spawn` is used).

## 10.8.0 — exceptions, Spawn, shell style, REPL

- Added TempleOS-style exceptions: `try { ... } catch { ... }`, `throw(expr);`
  and bare `throw;` to rethrow. Inside `catch` the thrown value is the
  predefined `I64` variable `except_argv` (TempleOS `Fs->except_argv`).
  Lowered to `setjmp`/`longjmp` with a thread-local handler stack; nested
  `try`, throwing from called functions, and `return`/`break`/`continue`
  out of a `try` all unwind correctly. An uncaught throw prints
  `Unhandled exception: 'Oops' (…)` and exits nonzero. Caveat: locals
  modified inside `try` and read in `catch` may be stale (the classic
  `setjmp` rule) — use `except_argv`, globals or the heap.
- Added `Spawn(Func, arg)` / `Spawn(&Func, arg)` / `Spawn(Func)`: runs a
  user function (zero or one non-`F64` parameter) on a new pthread and
  returns an `I64` handle; `Wait(handle)` joins it. `-pthread` is linked
  automatically when `Spawn` is used.
- Added paren-less function calls as statements (`Foo;`) for functions
  with no required arguments, HolyC shell style, with a helpful error
  when arguments are required.
- Added preprocessor macro stringification (`#param`, unexpanded argument
  text) and token pasting (`a ## b`, chainable) in `#define` bodies.
- Added `holycc repl`: an interactive HolyC shell that accumulates
  declarations and statements, recompiles and reruns the session after
  each chunk printing only new output, supports multi-line blocks,
  `:help`, `:reset`, `:quit`/`:exit`, and rolls back bad input. Bare
  expressions print their value. The input file argument is now optional
  in the CLI (validated manually) so existing invocations are unchanged.
- Fixed: the type checker now keeps the array type of global arrays, so
  indexing a global array inside a function no longer errors.
- New examples: `examples/exceptions.HC`, `examples/spawn.HC`,
  `examples/shell-style.HC` (each with `.expected`, run by the e2e suite
  with and without `--ssa-opt`).


- Added HolyC control-flow support for `goto`/labels and `case start...end:` ranges, with function-local target validation and end-to-end coverage.
- Refactor: AST enums renamed to `ExprKind` / `StmtKind`; `Expr` and `Stmt` remain as type aliases, so existing signatures keep working.
- Verified with Rust 1.75: `cargo build --all-targets` (warnings denied) and `cargo test` (all suites) pass; every example matches its expected output with and without `--ssa-opt`.

## 10.7.1 — SSA bridge, correctness fixes

- Added opt-in `holycc --ssa-opt`: lowers straight-line `I64` runs through the SSA optimizer (constant folding, CSE, dead stores) and writes them back as C-ready HolyC AST (`src/ssa_opt.rs`).
- Fixed: SSA construction now rejects an entry block with predecessors (a back-edge to the entry used to miscompile silently, with no Phi).
- Fixed: Phi(x, self) in a loop header now simplifies to `x`.
- Fixed: `I64` minimum value is emitted as a valid C expression.
- The CLI now runs the type checker, matching the library entry points.
- End-to-end tests run every example with and without `--ssa-opt`.
- Added `--ssa-report` (detailed optimizer counters) and `tests/ssa_fuzz.rs` (whole-pipeline differential fuzzing).
- Not compiled in the authoring environment (no Rust toolchain): run `cargo test` before release.


## 10.7.1

### Fixed
- Build: `LoopTargets` is now `Copy` (use-after-move in `cfg.rs`).
- SSA dead-code elimination no longer removes potentially trapping `Div`/`Rem` (e.g. unused `9 / 0`).
- Type checker accepts a string literal as the initializer of a `U8`/`I8` array when it fits (`U8 buf[32] = "..."`).
- User functions, globals, classes, fields, parameters and locals named like runtime helper macros (e.g. `Swap`) no longer break the generated C; the macro is `#undef`'d.
- Code is `cargo fmt`-clean and `clippy -D warnings`-clean, so the CI gates pass.

### Added
- SSA strength reduction (`x+0`, `x*1`, `x*0`, `x*2^k -> x<<k`, ...), reported by `--ssa-report`.
- `--emit-cfg-dot` (Graphviz output per function) and `--cache` (skip the C compiler when nothing changed).
- Frontend mutation fuzzing, typecheck integration tests, a runtime/compat-doc consistency test, and `cargo bench`.
- CI: warnings denied, extended fuzz, benchmarks build, example validation with the built compiler.

## 10.7.0 — SSA optimization passes

- Added a conservative SSA optimization pipeline: integer constant folding, copy/alias propagation, Phi simplification, local common-subexpression elimination, and iterative dead-code elimination.
- Added `SsaFunction::optimize_with_roots` so values consumed outside the current IR (for example, future return values) remain live during DCE.
- Constant folding preserves exceptional/undefined cases by leaving division by zero, signed division overflow, and invalid shift counts unchanged.
- Added optimizer regression tests for folding, dead code, safe exceptional cases, local CSE, and redundant Phi inputs.
- The SSA subsystem remains a standalone scalar library API; production AST-to-C99 lowering is not yet routed through it. Rust tests require Cargo/rustc and must be run in a Rust-enabled environment.

## 10.6.0 — Initial SSA construction and verification core

- Added an explicit pre-SSA scalar instruction/CFG API in `ssa`.
- Added reachable-block dominators, immediate dominators, dominator tree, and dominance-frontier computation for SSA construction.
- Added backward variable liveness and pruned iterated-dominance-frontier Phi placement.
- Added dominator-tree renaming, unique SSA value IDs, Phi incoming-edge population, and nested scalar expression lowering.
- Added an SSA verifier for CFG integrity, unique definitions, use-before-definition, dominance, Phi placement, and exact predecessor coverage.
- This is a standalone IR core: the existing HolyC AST/C99 compiler pipeline is not yet wired through it; scalar lowering and full pipeline integration remain future work.

## 10.5.0 — Control-flow analysis expansion

- Expanded the AST-derived CFG analysis API with graph validation, predecessor queries, reachability helpers, edge/block metrics, and cyclomatic complexity.
- Added post-dominators, immediate dominators, dominance frontiers, dominator trees, and reverse postorder traversal as analysis foundations for future SSA construction.
- Added back-edge detection, natural-loop extraction, loop-depth estimates, strongly connected components, and aggregate CFG metrics.
- Hardened dominator predecessor construction to use the actual block-vector index rather than trusting externally supplied block IDs.
- Updated the Go workbench and LSP server version to 10.5.0.
- These are AST-derived CFG analyses; they do not constitute an independent IR, SSA, LLVM backend, or ORC JIT.
- Rust compilation/tests were not run in environments without `cargo`/`rustc`.

## 10.4.0 — Type Analysis Preview

- Added a conservative AST type-checking pass for expressions, statements, initializers, calls, and returns.
- Integrated type checking into both public compilation entry points.
- Added tests for incompatible returns, numeric conversions, and non-lvalue assignment.
- Full language type compatibility and backend/IR/JIT features remain future work; see `RELEASE_10.4.0.md`.

# Changelog

## 10.2.0 — Workbench reliability and dependency integrity

- Added LSP hover documentation for common HolyCC runtime functions and conservative function document symbols.
- Improved REPL snippet completeness tracking for braces, parentheses and brackets; mismatched closing delimiters are sent to the compiler immediately. Increased scanner input limit to 4 MiB.
- Added deterministic `holycc.lock` generation and SHA-256 verification for local file/directory dependencies (`pkg lock`, `pkg verify`). Symlinks and special files are rejected to avoid ambiguous dependency content.
- Package builds now verify an existing lockfile and add local dependency paths to the compiler include search path.
- Expanded Go regression tests for LSP helpers, document symbols, delimiter handling and deterministic dependency hashing.
- This is a Workbench release only; the Rust compiler grammar and C99 backend are unchanged.

## 10.0.0 — Tooling milestone

- Added `--preprocess-only` to inspect macro-expanded source without entering later compiler stages.
- Added `--preprocess-output PATH` to save the expanded source directly.
- Added `--build-report PATH` for machine-readable JSON build metadata.
- Bumped the package and CLI version to 10.0.0.
- Clarified that this is a tooling milestone on the portable C99 backend, not full TempleOS compatibility or an LLVM/JIT release.


## 6.0.0 — Advanced Preprocessor

- Added fixed-arity function-like macros with comma-separated argument parsing and nested-parenthesis handling.
- Added variadic function-like macros through `...` and `__VA_ARGS__`.
- Added recursive expansion with a hard 32-level limit and explicit argument-count diagnostics.
- Macro expansion skips string literals, character literals, line comments and block comments.
- Added `#error` directive for deliberate compile-time failures.
- Added regression tests for nested calls, variadic arguments, literal/comment preservation, arity errors and recursion limits.
- Stringification (`#`) and token pasting (`##`) remain unsupported and are not claimed.


## v4.0.0 — Runtime expansion: strings, buffers, hashing and bit rotations

- Added `StrStartsWith` and `StrEndsWith` for null-safe prefix/suffix checks.
- Added `StrTrim`, an in-place whitespace trimmer that safely handles leading and trailing whitespace.
- Added `StrHash`, a deterministic 64-bit FNV-1a string hash (not a cryptographic hash).
- Added `StrReplace`, which returns a newly allocated string; callers must release it with `Free`. It rejects invalid inputs and checks output-size overflow.
- Added `FileReadAll` and `FileWriteAll` for whole-file binary I/O. `FileReadAll` allocates a NUL-terminated buffer and returns the byte count; callers own and must `Free` the buffer. `FileWriteAll` handles partial writes and reports failure.
- Added `MemSwap`, `RotL64`, and `RotR64`.
- Expanded the strict C runtime smoke test for every new helper. GCC and Clang both pass with `-std=c11 -Wall -Wextra -Werror` (POSIX feature-test macro enabled for the existing monotonic timer/sleep shim).
- This release expands the portable runtime API; it does not claim that parser-level features such as function-like macros, `goto`, `Spawn`, `lock`, JIT or LLVM code generation have been implemented.

## v3.7.0 — Safer runtime helpers and expanded utility surface

- Added overflow-checked array allocation helpers: `MAllocArray`, `CAllocArray`, and `ReAllocArray`. Multiplication overflow returns `NULL` instead of wrapping the allocation size.
- Added portable owned-string duplication (`StrDup`/`StrNew` now use the same C99-compatible helper), memory equality (`MemEq`), and character classification helpers (`IsAlpha`, `IsDigit`, `IsAlnum`, `IsSpace`, `IsUpper`, `IsLower`).
- Expanded math utilities with `Lerp`, `Mod`, `Tan`, `ATan2`, `Log`, `Log10`, `Exp`, and `IsFinite`.
- Extended runtime smoke tests for checked allocation, realloc preservation, overflow rejection, string duplication, memory equality and character classification.
- This is a runtime/API expansion only. It does not implement HolyC parser features such as function-like macros, `goto`, `try/catch`, `Spawn`, `lock`, or inline assembly. Those remain explicitly unsupported.
- Rust compiler tests were not run in this environment because `cargo` and `rustc` are unavailable; the C runtime smoke test was compiled with strict warnings and passed.

## v3.6.0 — Numeric literals and expanded portable runtime

- Lexer now accepts binary (`0b...`) and octal (`0o...`) integer literals, in addition to hexadecimal and decimal literals. Numeric digit separators (`1_000`, `0xFF_FF`, `1_2.5_0`) are ignored during parsing.
- Invalid digits after an explicit radix prefix and empty radix literals produce lexer errors.
- Expanded the portable runtime with file positioning/status helpers (`FileSeek`, `FileTell`, `FileFlush`, `FileRewind`, `FileEOF`, `FileError`), safer bounded string copy (`StrNCpy`), bounded concatenation (`StrCatN`), unsigned/base-aware conversions (`StrToU64`, `StrToI64Base`), and overlap-safe/zeroing memory helpers (`MemMove`, `MemZero`).
- Extended the C runtime smoke test for bounded strings, overlapping memory moves, numeric conversion and file seek/read behavior.
- These additions are portable extensions; they do not imply full TempleOS compatibility. Rust compiler tests remain unrun in this environment because `cargo`/`rustc` are unavailable.

## v3.5.0 — Preprocessor and identifier checking

- Added a preprocessor (`src/preprocess.rs`): `#define`, `#undef`, `#ifdef`, `#ifndef`, `#else`, `#endif` and `#include "file"` (equivalent to `import`). Object-like macros only; text in strings, character literals and comments is never substituted, and line numbers in diagnostics are preserved. Macros are scoped to the file that defines them.
- Semantic pass now rejects use of undeclared identifiers (locals, parameters, globals, functions and names provided by the embedded runtime are recognised).
- `Print` now widens format conversions that carry explicit `l`, `ll`, `z`, `j` or `t` length modifiers and casts the matching arguments, which removes C compiler format warnings. `h`/`hh` conversions are left unchanged.
- Added `examples/preprocess.HC` with a golden output file, and unit tests for the new behaviour (43 unit tests, 1 end-to-end test).
- `clap` is pinned to the 4.4 line so the crate builds on older stable toolchains (verified with Rust 1.75).
- `Cargo.lock` is now included.
- README rewritten.

## v3.4.0 — Foundation hardening (first step towards v4)

- Import resolution moved from the CLI into the library (`src/imports.rs`); new `compile_file_to_c(path, include_dirs)`. The CLI and the tests now share one implementation.
- End-to-end golden tests now cover imports (`examples/imports.HC` with `-I examples/lib`) and a deterministic tour of default arguments, `` ` `` power, chained comparisons, compound assignment and bit operations (`examples/defaults.HC`).
- Removed the stray `CHANGELOG.md.tmp`; changelog versions are now in one consistent, descending order (entries numbered 0.x predate the 3.x numbering and are listed at the end).

## v3.3.1 — رفع باگ‌های تولید کد، لکسر، پارسر و پاس معنایی

- `F64` literals are emitted with a decimal point (`10 / 4.0` no longer becomes integer division); NaN/Inf literals are emitted as valid C.
- Lexer accepts exponent floats (`1e3`, `2.5E-1`) and keeps multi-byte UTF-8 text in strings intact; NUL and other control characters are escaped as octal in generated C.
- `switch` cases now fall through like C/HolyC (no implicit `break`); all cases of one switch share one scope; `case` accepts negative integers and character literals.
- Parser: unary `+`; `(name) * x` / `(name) - 1` are no longer mis-parsed as casts.
- Semantic pass: a prototype may precede one definition; double definitions and conflicting declarations are rejected; `for` bodies may shadow the loop variable; zero-length arrays in `for` init are rejected.
- Optimizer: out-of-range or negative shifts are no longer constant-folded.
- Banner prints the real crate version; added `examples/switch.HC`.


## v3.3.0 — اعتبارسنجی محدوده‌ها و آرگومان‌های پیش‌فرض

- تشخیص پارامتر اجباری پس از پارامتر دارای مقدار پیش‌فرض؛ ترتیب نامعتبر پیش از تولید کد رد می‌شود.
- تشخیص تعریف تکراری متغیر محلی در یک محدودهٔ واژگانی.
- جلوگیری از تعریف مجدد پارامتر در بدنهٔ تابع.
- پشتیبانی از سایه‌اندازی نام در بلوک‌های تو‌در‌تو؛ محدوده‌های شاخه‌ها، حلقه‌ها و caseها جداگانه بررسی می‌شوند.
- تست‌های واحد جدید برای قواعد بالا.

این نسخه همچنان از C99 به‌عنوان بک‌اند استفاده می‌کند و هنوز ادعای LLVM، JIT یا سازگاری کامل با TempleOS ندارد.


## v3.2.0 — Polyglot Tooling Expansion

- Added a Ruby orchestration CLI for environment discovery and multi-language validation.
- Added a Java lexical source inspector for HolyC files.
- Added a Perl source metrics utility.
- Added a PHP JSON build-report validator.
- Added a Bash toolchain environment probe.
- Added an optional SQLite schema for local build history and diagnostics, plus an in-memory schema smoke test.
- Extended Makefile targets and documentation for the new tools.
- Kept the compiler frontend and current C99 backend unchanged; no LLVM/JIT support is claimed.


## v3.1.0 — زیرساخت چندزبانه و ابزارهای همراه

- انتقال کد C مربوط به Runtime به `runtime/holycc_runtime.h` و تعبیه آن در زمان ساخت با `include_str!`؛ فایل C تولیدی همچنان مستقل و خودبسنده می‌ماند.
- افزودن تست دود C برای عملیات بیت، توان صحیح، Clamp، رشته و حافظه.
- افزودن ابزار همراه Go با نام `holyccx`: بررسی ابزارهای نصب‌شده (`doctor`)، اعتبارسنجی فایل‌ها (`check`)، ساخت (`build`) و بنچمارک زمان ساخت با گزارش JSON (`bench`).
- افزودن ابزار اعتبارسنجی Python برای کامپایل و اجرای تست Runtime و در صورت ارائه مسیر باینری، بررسی نمونه‌های HolyC.
- افزودن مدل نمایشی TypeScript برای گزارش‌های ساخت در `studio/`.
- افزودن گردش‌کار CI مستقل برای Go و Runtime C.

محدودیت: در محیط توسعه فعلی Rust/Cargo در دسترس نیست؛ بنابراین کامپایل کامپایلر Rust و تست‌های Cargo اجرا نشده‌اند. Go و C و Python در این محیط قابل‌آزمایش‌اند. TypeScript به‌صورت منبع و بدون نصب وابستگی‌ها اضافه شده و typecheck آن در این محیط اجرا نشده است.


## 3.0.0 — 2026-12-18

- Added C-toolchain optimization levels, debug symbols and sanitizer flags.
- Added assembly and object-file output modes.
- Added repeatable HolyC import search directories (`-I`).
- Added repeatable linker library and raw C compiler argument forwarding.
- Improved semantic validation for duplicate switch cases and zero-length arrays.
- Added CI workflow, Makefile, ignore rules and multi-file import example.
- Kept the C99 backend; no direct machine-code, LLVM, JIT or REPL support is claimed.


## Pre-3.0 history (old 0.x numbering)

### v0.4.0

- Added a dedicated semantic-validation pass after import expansion.
- Detects duplicate global/function/type symbols, duplicate class fields, duplicate function parameters, unknown named aggregate types, repeated `default` labels, and `break`/`continue` used outside valid control-flow contexts.
- `--check` now validates semantic constraints as well as lexing, parsing, and imports.
- Validation is performed before code generation, so invalid programs fail early with actionable diagnostics.
- Inspired by the staged front ends used by established HolyC implementations (lex/preprocess/parse/lower) while retaining this project's Rust + C99 backend.

### v0.3.0

- Added `--check` to validate the input and recursively imported files without generating C or invoking a native compiler.
- Added explicit lexer errors for unterminated block comments, strings, and malformed character literals.
- Added parser EOF guards for aggregate declarations, blocks, switch statements, parameter lists, and call arguments.
- Added recognition of named aggregate types in local declarations, including pointer declarations.
- Moved aggregate forward declarations and definitions ahead of function prototypes and ordinary declarations in generated C.
- Made integer constant folding safe for signed division/remainder and negation overflow cases.
- Added unit tests for lexer, parser, optimizer, and aggregate code generation.
- Added `examples/aggregates.HC`.

### v0.2.0

- Existing baseline release; see README for its feature list.

## [5.0.0] - 2026-12-18

### Added
- C11 arena allocator with alignment and bulk reset.
- Growable binary buffer API.
- IEEE CRC-32, strict UTF-8 validation, and path-extension helpers.
- Runtime smoke tests for new APIs and edge cases.

### Notes
- This is a runtime foundation release, not an LLVM/JIT/compiler-front-end milestone.
- Arena and buffer APIs are not thread-safe.

## [10.1.0] - Workbench expansion

- Added `holyccx lsp`, a stdio JSON-RPC language server with document sync,
  compiler-backed diagnostics, and basic HolyC/runtime completions.
- Added `holyccx repl` for compile-and-run snippet submissions.
- Added `holyccx llvm` to emit LLVM IR through Clang's C frontend and `holyccx
  jit` to execute that IR with `lli` when available.
- Added `holyccx debug` to build with debug symbols and launch LLDB/GDB.
- Added `holyccx pkg init/show/add/build` and a JSON project manifest.
- Added tests for LSP framing and REPL delimiter handling.

Scope note: these are companion-workbench capabilities. The compiler backend
remains C99; this release does not claim a native LLVM backend, ORC JIT, full
LSP feature set, remote package registry, or persistent interpreter.

## 10.3.0 — Control-flow analysis foundation

- Added a public AST-derived control-flow graph API (`cfg::ControlFlowGraph`).
- Added CFG reachability, unreachable-block reporting, and iterative dominator-set analysis.
- Added structured lowering for if/else, while, do/while, for, switch, break,
  continue, and return paths. This is an analysis graph, not yet a machine IR or SSA.
