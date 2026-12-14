---
title: "Rust Notes"
layout: default
parent: Contribute
grapharch:
  subject: urn:grapharch:docs:topic:other:contribute:rust
permalink: /other/contribute/rust/
---

# Rust Notes

## Installation

See [Rust installation](./rust-install.md).

## Updating

Regularly update your Rust toolchain with the following command which
takes care of everything:

```shell
rustup update
```

## GraphArch Rust Documentation

To generate the technical documentation of GraphArch, from the source code,
run the following command:

```shell
cargo doc --open
```

## Upgrade Dependencies

The `Cargo.toml` file in the root of the [repository](https://github.com/EKGF/grapharch/blob/main/Cargo.toml) specifies all the dependent rust packages (called "crates") and their version numbers.

As a developer, in your clone of the repo, you can upgrade these dependencies to their
latest versions by using the following command:

```shell
cargo upgrade
```

## Build from source

Build from source when contributing or testing unreleased changes. Normal
installation uses the [prebuilt channels](../../usage/getting-started.md).

Install the [development prerequisites](rust-install.md),
then run:

```sh
git clone https://github.com/EKGF/grapharch.git
cd grapharch
cargo build --release --locked -p grapharch
./target/release/grapharch --help
```

The repository is one Cargo workspace: the root package is the `grapharch`
CLI and `crates/` holds the stage and suite crates it is built from (see the
[code layout](../architecture/README.md#code-layout)).

On Windows, the executable is `target\release\grapharch.exe`. To generate this
repository's documentation with the built executable:

```sh
./target/release/grapharch publication build-site \
  --source docs \
  --definitions docs/grapharch.ttl \
  --project urn:grapharch:docs \
  --target urn:grapharch:docs:website \
  --output-root output/docs
```

Open `output/docs/site/index.html`, or serve that directory with your preferred
local web server. The [examples guide](../../usage/examples.md) contains contributor commands
for running individual fixtures and their tests.

For separate collection, planning, rendering, and inspection commands, see the
[publication pipeline guide](../../usage/publication-pipeline.md). Check the
[status page](../status.md) before relying on a planned capability.
