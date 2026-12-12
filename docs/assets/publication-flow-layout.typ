#import "@preview/fletcher:0.6.0": diagram, edge, node

#let flow(ink, muted, accent, card-fill, card-stroke, center-fill, center-ink, vertical: false) = {
  set text(font: "Roboto", fill: ink, size: 15pt)
  let card(title, items) = [
    #text(weight: "bold", size: 18pt, title)
    #v(7pt)
    #set text(fill: muted)
    #set par(leading: 5pt)
    #items
  ]
  let stage(number, name) = text(fill: accent, weight: "bold")[#number #name]
  let inner(number, name) = text(fill: center-ink)[#number #name]

  let position(step) = if vertical { (0, step) } else { (step, 0) }
  diagram(
    spacing: if vertical { (0pt, 54pt) } else { (100pt, 0pt) },
    node-stroke: 0.8pt + card-stroke,
    node-fill: card-fill,
    node-inset: 14pt,
    node-corner-radius: 10pt,
    edge-stroke: 1.5pt + accent,
    node(position(0), card([Source material], [
      Ontologies · Taxonomies \
      Datasets · SHACL shapes \
      Markdown · Git history
    ])),
    edge(position(0), position(1), "-|>", stage("1", "Collect")),
    node(position(1), [
      #text(fill: center-ink, weight: "bold", size: 22pt)[GraphArch]
      #v(4pt)
      #text(fill: center-ink)[Knowledge graph]
      #v(8pt)
      #set par(leading: 5pt)
      #inner("2", "Reason") \
      #inner("3", "Document") \
      #inner("4", "Assemble") \
      #inner("5", "Resolve publications")
    ], fill: center-fill, stroke: accent, inset: 16pt),
    edge(position(1), position(2), "-|>", stage("6", "Render")),
    node(position(2), card([Publications], [
      Documentation sites \
      Specifications · PDFs \
      Datasets · Spreadsheets
    ])),
  )
}
