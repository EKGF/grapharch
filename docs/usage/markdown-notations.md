---
title: Markdown notations
layout: default
parent: Usage
grapharch:
  subject: urn:grapharch:docs:topic:usage:markdown-notations
permalink: /usage/markdown-notations/
---

# Markdown notations

Many tools add notations to Markdown. GraphArch reads those below without a
setting, and shows them in the website, the PDF and the search text.

| You write | You get |
| --- | --- |
| `==text==` | Marked text |
| `H~2~O` | Text below the line |
| `x^2^` | Text above the line |
| `^^text^^` | Added text, with a line below it |
| `{++text++}`, `{--text--}`, `{~~old~>new~~}`, `{==text==}`, `{>>remark<<}` | The additions, deletions, replacements, marks and remarks of a review (CriticMarkup) |
| `++ctrl+c++` | Keys, when each part is the name of a key |
| `:smile:` | An emoji, by the names that GitHub uses. A PDF shows the name, because its fonts have no emoji |
| `https://example.org`, `www.example.org`, `me@example.org` | A link |
| `## Title {#name}` | A heading that `#name` leads to |
| A term, and below it a line that starts with `: ` | A definition list |
| `<sub>`, `<sup>`, `<kbd>`, `<mark>`, `<ins>`, `<del>` | The same as in HTML |
| `<details>` with a `<summary>` | A part that the reader opens. A PDF shows it open |

Links to a heading with an emoji keep working: `## :tada: New` is at
`#tada-new`.

## Ordinary text stays as it is

Nothing changes in code, addresses, formulas such as `$x^2^$`, and other HTML.
In prose, a notation counts only when it cannot be something else:

- A mark has no space on its inside, and does not start after a letter or a
  quotation mark. So `a == b` and `"5"^^xsd:integer` stay as they are.
- `~` and `^` need a letter, digit or `)` directly before them and at most ten
  letters or digits between them. So `~5 to ~10` and `2^10^3` stay as they are,
  and `~text~` is still struck through.
- `C++`, `i++` and `++i++` are no keys.
- A colon needs a space after it to start a definition.
- An address such as `http://localhost:8080` or `https://example.org/{id}` is
  no link.

Write a backslash before a sign to keep it: `\==text==`.

## Choose the notations

`ga:markdownNotation` says which notations count in a project:

```turtle
@prefix ga: <https://ekgf.org/ontology/grapharch#> .

<urn:example:website> a ga:Project ;
    ga:markdownNotation "github" .
```

| Value | Notations |
| --- | --- |
| `standard` | All of the above. This is the default |
| `github` | Only those of GitHub: links, emoji and HTML elements |
| `all` | Also `++text++` for added text |

A page can state its own value in its front matter:

```yaml
grapharch:
  markdown_notation: all
```

The HTML elements count with every value. `ga:smartSymbols` is a separate
setting for dashes, arrows and other typographic symbols. The setting is for the
pages of a website; a Markdown document of a pinned Git revision has the HTML
elements only.
