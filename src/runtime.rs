//! Runtime shim source is kept as a standalone C header and embedded into
//! generated translation units at compile time. This keeps generated C
//! self-contained while allowing the runtime to be tested independently.
pub const PRELUDE: &str = include_str!("../runtime/holycc_runtime.h");
