#import "@preview/fletcher:0.6.0": diagram, edge, node

#set page(width: auto, height: auto, margin: 12pt, fill: rgb("#f3f4fa"))
#set text(font: "Libertinus Serif", fill: rgb("#222941"), size: 15pt)

#let accent = rgb("#414eac")
#let muted = rgb("#47516b")
#let card(title, items) = [
  #text(weight: "bold", size: 18pt, title)
  #v(7pt)
  #set text(fill: muted)
  #set par(leading: 5pt)
  #items
]

#diagram(
  spacing: (100pt, 0pt),
  node-stroke: 0.8pt + rgb("#cdd2e7"),
  node-fill: white,
  node-inset: 14pt,
  node-corner-radius: 10pt,
  edge-stroke: 1.5pt + accent,
  node((0, 0), card([Source material], [
    Ontologies · Taxonomies \
    Datasets · SHACL shapes \
    Markdown · Git history
  ])),
  edge("-|>", text(fill: accent, weight: "bold")[Collectors]),
  node((1, 0), [
    #text(fill: white, weight: "bold", size: 22pt)[GraphArch]
    #v(4pt)
    #text(fill: rgb("#e2e6ff"))[Knowledge graph]
  ], fill: accent, stroke: accent, inset: 16pt),
  edge("-|>", text(fill: accent, weight: "bold")[Renderers]),
  node((2, 0), card([Publications], [
    Documentation sites \
    Specifications · PDFs \
    Datasets · Spreadsheets
  ])),
)
