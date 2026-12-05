# Theme conformance gallery

These original Markdown specimens belong to GraphArch and use its MIT license.
They exercise the shipped theme catalogue without a second renderer or copied
third-party page. The builder materializes byte-identical specimen inputs outside
the engine's Git checkout so repository discovery cannot include GraphArch's own
code, data or repository-derived PDF identity. Every theme renders the same landing page, reading page and
PDF; the website links to its PDF, and each build retains `documentation.nq`.

```sh
python3 examples/theme-guide/build.py --output output/theme-gallery -- /path/to/grapharch
```

The output directory must not already exist. Serve it over HTTP and open
`repository/site/index.html`, or use the preview paths in `report.json`.
Use `--theme ekgf-project` for a focused build. A missing HTML page, PDF,
download link or graph is a hard error. The command prefix after `--` can be
the verified CI engine runner as well as a local executable.

The [theme style guide](../../docs/usage/theme-style-guide.md) defines the shared
contract; the [gallery](../../docs/usage/theme-gallery.md) links the published
specimens. Run the existing project-content-width browser check on the project
specimen; the EKGF project edge-rule check also measures the logo divider and
mobile overflow. The examples do not introduce a new UI ontology.
