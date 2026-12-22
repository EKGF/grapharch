# grapharch-preview

GraphArch preview server: serves a website on this computer, rebuilds it when its sources change and reloads the open pages.

This crate is the preview server behind `grapharch serve` of [GraphArch](https://github.com/ekgf/grapharch), published as a separate crate of the `grapharch` workspace. It is an internal building block of the `grapharch` CLI; its API follows the workspace version and carries no stability promise of its own.
