---
title: Theme specimen
nav_order: 1
permalink: /
grapharch:
  subject: urn:grapharch:theme-guide:home
  hero: landing
  feature_sections: [components]
---
# Theme specimen

One source, seven themes, matching HTML and PDF editions.

[Read the guide](guide.md)

## Components

### Shared structure

Headings, links and content retain their meaning in every output format.

### Consistent identity

The selected theme supplies the house style; content does not carry CSS.

## A reading section

The content column contains prose, lists, code and tables. A short paragraph
keeps a readable measure; a table may use more of the available width.

- Preserve the source's meaning.
- Keep keyboard focus visible.
- Make the PDF available from the website.

| Component | HTML | PDF |
| --- | --- | --- |
| Navigation | Links and sidebar | Linked contents |
| Code | Literal source | Literal source |
| Tabs | Interactive panels | All panels in source order |

```sh
grapharch --help
```
