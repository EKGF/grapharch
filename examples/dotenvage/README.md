# Rust project documentation with automatic configuration

This showcase publishes [dotenvage](https://github.com/legra-ai/dotenvage) at commit `234d7d31cd16a6b80623e0c6325877c8852f8e4d`, including the authored guides and frontmatter used by its [own documentation site](https://legra-ai.github.io/dotenvage/). dotenvage is a Rust crate and command-line tool with Node.js and Python bindings, maintained by DataRoad Inc and dual-licensed under MIT or Apache-2.0. Both license texts are retained as downloadable publication assets.

GraphArch applies the same automatic project configuration as `grapharch build`. The selected README, `docs/`, contributing guide and binding guides supply the content; their frontmatter supplies page titles, routes and navigation order. No repository file is executed.

The README is the home page. Search, provenance and the retained documentation graph are generated. Rust API reference from rustdoc is not yet extracted; the crate's API documentation remains on docs.rs.
