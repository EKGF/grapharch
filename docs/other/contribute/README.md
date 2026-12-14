---
title: Contribute
layout: default
parent: Other
nav_order: 5
permalink: /contribute/
grapharch:
  subject: urn:grapharch:docs:topic:other:contribute
---

# Contributing to GraphArch

You're very welcome to contribute to GraphArch!
Thank you for considering contributing to **GraphArch**!

We appreciate your interest in improving this
project, and we're excited to work with you.
This document provides guidelines to help you
get started with contributing to GraphArch.

## Contributors

GraphArch contributors include:

- Anthony B. Coates — feedback on the readability of SHACL SPARQL constraints.
- Marcel Fröhlich
- Carl Mattocks
- Pete Rivett
- Tony Seale

## How Can You Contribute?

There are several ways you can contribute to GraphArch:

1. **Report Bugs**:

   If you come across a bug, please create an
   issue describing the problem and how to
   reproduce it using [GitHub Issues](https://github.com/ekgf/GraphArch/issues).

2. **Suggest New Features**:

   If you have an idea for a new feature or an
   enhancement, feel free to open an issue to
   discuss it using [GitHub Issues](https://github.com/ekgf/GraphArch/issues).

3. **Code Contributions**:

   You can contribute to the development of
   GraphArch by fixing bugs,
   adding new features,
   or improving the documentation.

   See [Contribute Code](contribute-code.md) for more details.

4. **Improve Documentation**:

   Documentation is key to making GraphArch
   accessible.
   You can help by improving existing
   documentation or writing new guides.

## Contributor License Agreement (CLA)

To contribute to this project, you must sign
the Contributor License Agreement (CLA).
We use [CLA assistant](https://cla-assistant.io/) to streamline this process.
You will be prompted to sign the CLA when you
make your first contribution.

[![CLA assistant](https://cla-assistant.io/readme/badge/EKGF/GraphArch)](https://cla-assistant.io/EKGF/GraphArch)



## Guidelines

### Coding Standards

Please ensure your code follows best practices
and is formatted correctly.
`rustfmt` must be used before committing,
and this will be verified by a
[GitHub Actions workflow](https://github.com/EKGF/grapharch/blob/main/.github/workflows/rust-ci.yml),
just like the [Conventional Commits check](https://github.com/EKGF/grapharch/blob/main/.github/workflows/check-commits.yml).

### Testing

Ensure that you write tests for new features
or bug fixes.
Use `cargo test` to run the tests of every workspace crate, or
`cargo test -p grapharch-<crate>` for one crate, and verify that everything
works as expected.

The documentation site and its restored-graph test use the homepage's
Fletcher diagram. With Typst 0.15.1 installed, provision the pinned packages
before building the site or running the full test suite from the repository root:

```sh
export GRAPHARCH_TYPST_PACKAGES="$PWD/output/typst-packages"
mkdir -p "$GRAPHARCH_TYPST_PACKAGES"
typst compile --ignore-system-fonts --package-cache-path "$GRAPHARCH_TYPST_PACKAGES" docs/assets/publication-flow.typ output/publication-flow.svg
```

## Code of Conduct

We follow the [Contributor Covenant Code of Conduct](https://www.contributor-covenant.org/version/2/1/code_of_conduct/).
By participating, you are expected to uphold this code.
Please report any behavior that violates this code to
[info@ekgf.org](mailto:info@ekgf.org).

## Issues and Feature Requests

If you encounter any issues, have questions
&mdash; or have feature requests &mdash; please open an issue on the
[GitHub issues page](https://github.com/ekgf/grapharg/issues).

## Contact

If you have any questions, feel free to reach out at [info@ekgf.org](mailto:info@ekgf.org).

---

Thank you for helping us make GraphArch a great tool for the community!
