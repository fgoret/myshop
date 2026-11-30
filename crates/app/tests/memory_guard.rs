//! Spawn-level pin of the memory guard (ticket 04; the guard itself is
//! `src/allocator.rs` — mirroring spider7's `src/allocator.rs`). A 1-byte
//! `MYSHOP_MEM_LIMIT` makes every request blow the budget, so the spawned
//! `myshop` binary must exit 101 and open stderr with the exact
//! "[CRITICAL]" line followed by a symbolized backtrace (the `#[global_allocator]`
//! path runs inside the real binary, not the in-process tests).
//!
//! Mirrors the source `spider7` crate `app`'s `tests/memory_guard.rs`;
//! the `MYSHOP_MEM_LIMIT` env and the `myshop` binary name are the
//! myshop re-prefixes of `SPIDER7_MEM_LIMIT` / `spider7`. One pin drifts
//! with the rename: the binary target is `myshop` (the `[[bin]]` in
//! `app/Cargo.toml`), so the symbolized frames carry `myshop::`, not
//! spider7's `app::` (rustc builds the bin crate under the target name).

use std::process::{Command, Stdio};

#[test]
fn oversize_heap_exits_101_with_a_critical_line_and_symbolized_backtrace() {
    let out = Command::new(env!("CARGO_BIN_EXE_myshop"))
        .env_clear()
        .env("REQUEST_METHOD", "GET")
        .env("SCRIPT_NAME", "/myshop")
        .env("PATH_INFO", "")
        .env("CONTENT_LENGTH", "0")
        .env("QUERY_STRING", "m=home&c=home&a=home")
        .env("MYSHOP_MEM_LIMIT", "1")
        .stdin(Stdio::null())
        .output()
        .expect("spawn the built myshop binary");

    assert_eq!(
        out.status.code(),
        Some(101),
        "exit 101 pins the guard's abort path; stderr:\n{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let stderr = String::from_utf8_lossy(&out.stderr);
    let first_line = stderr.lines().next().unwrap_or_default();
    assert_eq!(
        first_line, "[CRITICAL] Memory limit of 1 bytes exceeded!",
        "the guard's opening stderr line is exact; stderr:\n{stderr}"
    );
    // The symbolizer runs before exit(101): at least one frame carries a
    // name from this bin target (`myshop` — the `[[bin]]` name).
    assert!(
        stderr.contains("myshop::"),
        "the backtrace is symbolized (a myshop:: frame); stderr:\n{stderr}"
    );
}
