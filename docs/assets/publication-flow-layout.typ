#import "@preview/fletcher:0.6.0": diagram, edge, node

#let flow(ink, muted, accent, card-fill, card-stroke, center-fill, center-ink) = {
  set text(font: "Roboto", fill: ink, size: 15pt)
  let card(title, items) = [
    #text(weight: "bold", size: 18pt, title)
    #v(7pt)
    #set text(fill: muted)
    #set par(leading: 5pt)
    #items
  ]

  diagram(
    spacing: (100pt, 0pt),
    node-stroke: 0.8pt + card-stroke,
    node-fill: card-fill,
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
      #text(fill: center-ink, weight: "bold", size: 22pt)[GraphArch]
      #v(4pt)
      #text(fill: center-ink)[Knowledge graph]
    ], fill: center-fill, stroke: accent, inset: 16pt),
    edge("-|>", text(fill: accent, weight: "bold")[Renderers]),
    node((2, 0), card([Publications], [
      Documentation sites \
      Specifications · PDFs \
      Datasets · Spreadsheets
    ])),
  )
}
