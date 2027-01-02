# ADR 0001: All I/O is asynchronous, and file I/O goes through `async-fs-io`

Status: Accepted.

## Decision

Every I/O operation in this repository is asynchronous. Code awaits each operation on a
file, a directory, a pipe, a socket, or a standard stream, and no code path blocks a thread
while it waits for one.

All file and directory I/O goes through
[`async-fs-io`](https://crates.io/crates/async-fs-io), the crate that is the single
filesystem boundary for Rust code of Legra and of the Enterprise Knowledge Graph Forum. It
provides awaited filesystem operations, reads with a stated upper bound, streaming directory
access, and temporary files and directories.

The rule covers library, binary, test, benchmark, example, and helper code alike.

- No code calls a filesystem interface directly. `std::fs`, `tokio::fs`, and platform calls
  that open, read, write, or inspect a file are used only inside `async-fs-io`.
- No code asks the filesystem a question through a path. `Path::exists`, `Path::is_file`,
  `Path::is_dir`, `Path::metadata`, `Path::canonicalize`, and their relatives are blocking
  system calls; the awaited operations of `async-fs-io` answer the same questions.
- No type implements, accepts, or returns `std::io::Read`, `std::io::Write`,
  `std::io::BufRead`, or `std::io::Seek`. Text is written through `core::fmt::Write`, bytes
  into a buffer, and a stream of bytes through an asynchronous interface.
- No code moves blocking I/O onto another thread with `spawn_blocking`, `block_in_place`, or
  a thread of its own, and no code uses the blocking interface of a library.
- No code waits for a future by blocking. `block_on` and its relatives appear nowhere, in
  tests as little as elsewhere; the runtime starts once, at the entry point of a program or
  of an asynchronous test, and everything below it awaits.
- No public interface has a blocking counterpart. An asynchronous function is the only form
  of an operation that performs I/O.

## Rationale

A blocking call holds its thread until the operating system answers. In an asynchronous
program that thread belongs to the executor, so one slow disk or one unresponsive peer
stalls every task that shares it. The delay appears far from its cause and only under load.

A single filesystem boundary keeps the operations in one place, where reads are bounded,
failures carry the operation and the path, and one change reaches every caller. A rule with
no exceptions is also the only form a check can enforce: an interface that merely permits
blocking I/O is eventually used for it.

## Consequences

- A crate that performs no I/O has no dependency on `async-fs-io` or on an asynchronous
  runtime. A crate may place its filesystem code behind a Cargo feature, so that a user who
  needs only values does not receive it.
- An operation that `async-fs-io` lacks is added to `async-fs-io`. A direct call in the
  meantime is not an alternative.
- A check in continuous integration fails when source code names a forbidden interface.
