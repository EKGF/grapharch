# Ontology format fixtures

`pizza.ttl` is authored for GraphArch's tests. Every other file is the same
graph in another syntax, generated from it with rdflib's `rdfpipe`
(`pizza.nt`, `pizza.rdf`, `pizza.jsonld`); `pizza.nq` and `pizza.trig` place
the graph in the named graph `<https://example.org/pizza>`, `pizza.owl` is a
copy of `pizza.rdf` and `pizza.n3` a copy of `pizza.ttl`. `pizza.ofn`,
`pizza.omn`, `pizza.owx`, `pizza.owj` and `pizza.owjl` are authored by hand in
the OWL 2 structural syntaxes; mapped to RDF they give the statements of `pizza.ttl`.
