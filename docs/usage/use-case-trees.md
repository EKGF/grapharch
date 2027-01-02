---
title: EKGF use-case trees
parent: Documentable Things
nav_order: 6
permalink: /usage/use-case-trees/
grapharch:
  subject: urn:grapharch:docs:topic:usage:use-case-trees
---

# EKGF use-case trees

## Example: ownership and reuse

```turtle
@prefix uc: <https://ekgf.org/ontology/use-case#> .
@prefix rdfs: <http://www.w3.org/2000/01/rdf-schema#> .

<urn:uuid:01a2cd9d-e5c3-7abb-842e-cec775efa858> a uc:UseCase ;
    rdfs:label "Customer insight"@en ;
    rdfs:comment "Understand a customer's situation."@en .
<urn:uuid:01a2cd9d-e5c6-7bb7-994b-35224d56d890> a uc:UseCase ;
    rdfs:label "Customer overview"@en ;
    rdfs:comment "Present a consolidated customer overview."@en ;
    uc:partOf <urn:uuid:01a2cd9d-e5c3-7abb-842e-cec775efa858> .
<urn:uuid:01a2cd9d-e5d5-7497-b71d-d6fb87553e33> a uc:UseCase ;
    rdfs:label "Reference information"@en ;
    rdfs:comment "Supply reusable reference information."@en ;
    uc:usedIn <urn:uuid:01a2cd9d-e5c6-7bb7-994b-35224d56d890> .
```

**Customer overview** belongs to **Customer insight**. **Reference information**
is reused by the overview without becoming its child. The generated reference
shows these distinct relationships and a neighborhood diagram for each case.

Each use case, story, persona, outcome and data element is identified by an
[EKGID](ekgid.md), which `grapharch ekgid` prints. Every build checks them.

Compare the [complete source](https://github.com/EKGF/grapharch/blob/main/examples/use-cases/use-cases.ttl)
with the [generated use-case guide](https://ekgf.org/grapharch/showcases/artifacts/use-cases/website/index.html)
and [PDF](https://ekgf.org/grapharch/showcases/artifacts/use-cases/review/example-spec-use-cases.pdf).
Open **Customer overview** and follow its ownership and reuse links.

## Use cases as website pages

`grapharch build`, and every configured website, needs no setup for this. An
RDF file that defines a `uc:UseCase` is recognized by what it states, not by
its name, and the website gets a **Use cases** chapter.

### Which files belong to the use cases

The topmost directory with a file that defines a use case is the root of a
tree, and the RDF, SPARQL and Markdown files in it and beneath it are read
together:

- They become **one** `dcat:Dataset`, with one `dcat:Distribution` for each
  file found. The dataset has one page, which lists the files, and its files
  have no pages of their own. Data → Datasets has an entry for that page
  only on a website that does not show the Use cases chapter.
- A file with an `owl:Ontology` keeps its ontology page and is not claimed.
- Use cases at the root of the documented directory claim only their own
  files, so that a repository's other files stay what they are.
- A file that defines a `uc:UseCaseStereoType`, an `outcome:OutcomeStereoType`
  or a `story:StoryStereoType` is claimed wherever it is.

| Companion | Belongs to |
| --- | --- |
| `.rq`, `.ru`, `.sparql` | the story implementation that names it with `story-impl-sparql#fileName`: the nearest file of that name in the directory of the RDF file that says so, or above it |
| `.md` | the use case or story its directory defines. When a directory defines several, the one whose slug or RDF file has the same name; a directory that defines none belongs to the nearest one above it that does |

The query text becomes the implementation's `story-impl-sparql#sparql`, the
Markdown text the distribution's `ga:documentText`. A companion is at most
256 KiB of UTF-8. A Markdown file that is claimed is part of its use case's
or story's page and is not an ordinary page as well. A link to the file from
any other page leads to the use case's or story's page, and a link to one of
its headings to that heading there.

### Every file is kept, byte for byte

A use case is more than the files GraphArch can read. Its tree can hold a
spreadsheet, sample data or a picture, and a package of the use case will have
to hand out each of them unchanged. So every file in a tree of use cases is
also kept as it is, whatever its kind: a CSV file, an XLSX workbook, a PNG
image, and the RDF, SPARQL and Markdown files themselves with the line endings
they have. The text that a page shows still has its line endings normalised;
keeping the original does not change what is read from a file.

- Hidden files, files and directories whose name starts with `_`, and files
  that Git ignores are never kept, nor is anything else that
  [source discovery](../collectors/repositories.md) leaves out.
- One file of more than 16 MiB is left out, and the build reports
  `original-file-too-large` with its name and size.
- GraphArch only reads the repository and never writes into it.

No page shows these files yet. The
[Original File Collector](../collectors/original-files.md) describes what the
documentation graph holds of each.

### What is in each package

GraphArch decides which packages the use cases of a repository give, and which
files each package holds. It records the decision in the documentation graph;
no archive is written yet and no page shows it yet.

#### Which use cases have a package

How a use case is packaged is decided in this order:

1. A root, a use case that is part of no other, is packaged alone.
2. A part of a use case whose stereotype says `use-case:canIncludeParts false`
   is packaged alone.
3. Otherwise its own `use-case:packaging` decides.
4. Otherwise the `use-case:defaultPackaging` of its stereotype decides.

A stereotype that states no value of a rule has the value of the stereotype it
is a `use-case:subStereoTypeOf`; the nearest value wins.

| Packaging | The use case is |
| --- | --- |
| `use-case:PackagingWithParentOnly` | inside the package of its parent, with no package of its own |
| `use-case:PackagingWithParentAndAlone` | inside the package of its parent, and it has its own package too |
| `use-case:PackagingAlone` | not inside the package of its parent; its own package is a dependency of it. The package of the parent stops here: the parts below are not in it either |

A package so holds its use case, every part that goes with its parent, the
parts of those parts, and so on down to each part that is packaged alone.

GraphArch has no copy of the EKGF Use Case Ontology: it reads the stereotypes
and their rules from the files it collects, like their names. A repository
that uses the stereotypes of that ontology has the ontology among its sources.
Where the files do not say, GraphArch decides as follows and still builds the
website:

| The files say | GraphArch decides |
| --- | --- |
| no stereotype states `canIncludeParts`, or the parent has no stereotype | the parent can include parts |
| no packaging and no default packaging | alone, with `use-case-packaging-undecided` |
| a default to go with the parent, on a root or under a parent that includes no parts | alone; a default never contradicts |
| a stated packaging with the parent, on a root, under a parent that includes no parts, or with several parents | alone, with `use-case-packaging-contradiction` |
| several values of `use-case:packaging`, or one that is none of the three | alone, with `use-case-packaging-invalid` |
| the nearest values of a rule differ between the stereotypes | the parent includes no parts, or the use case has no default, with `use-case-stereotype-rules-disagree` |
| a packaging with the parent, and no collected file defines the parent | alone, with `use-case-part-parent-elsewhere`: an included part is in the repository of its parent |

#### A package needs an EKGID

A package is named by the [EKGID](ekgid.md) of its use case. A use case whose
identifier is no EKGID has its page and no package, and is inside no package:
the package of its parent leaves it and its files out. The same holds for an
EKGID that several files define. The build reports these as `ekgid-wrong` and
`ekgid-duplicate`, and nothing more here.

#### Which files a package holds

A package holds the files of its use case and of the parts inside it. What a
file says decides first; where it stands decides only when it says nothing
that is recognised.

1. A file that defines a use case, or a story, an implementation, a persona
   or a set of data elements of it, belongs to that use case.
2. A companion file goes with what it accompanies: the query of a story
   implementation, or the text beside a use case or story.
3. A file that defines several use cases goes whole into each.
4. Any other file belongs to the use case defined in the nearest directory at
   or above it. The top directory of the sources is the directory of no use
   case.
5. A file with no use case at or above it is in no package of a use case.
   Shared definitions such as the stereotypes are not copied into a package.

Only [files that are kept](#every-file-is-kept-byte-for-byte) can be in a
package, at `files/` and the path they have in the repository. A file of more
than 16 MiB is named in its package without its bytes. A package of more than
64 MiB is not decided: the build reports `use-case-package-too-large`, and the
page of the use case is still built.

#### What the documentation graph holds

| Statement | Meaning |
| --- | --- |
| `?useCase ga:effectivePackaging ?packaging` | how the use case is packaged after the rules |
| `?useCase ga:packageRefusal ?reason` | why it has no package, or is in none: `ga:PackageWithoutEkgid`, `ga:PackageEkgidUsedTwice`, `ga:PackageTooLarge`, `ga:PackageWithoutContainer` |
| `?package a ekg-package:Package ; ekg-package:artifact ?useCase` | a package and the use case it is of |
| `?package ekg-package:includedPart ?part` | every use case inside it, a part of a part too |
| `?package ga:separatePart ?part` | a part where the package stops |
| `?package ga:leftOutPart ?part` | a part that goes with its parent but is in no package |
| `?package ga:packageFile [ ga:packagedFile ?file ; ga:pathInPackage ?path ; ga:fileRule ?rule ]` | a file, its path in the package, and the rule that puts it there |

### Which terms are read

The pages read the terms the EKGF ontologies have now:

| Fact | Stated as |
| --- | --- |
| the parent of a use case, and use cases it is used in | `uc:partOf`, `uc:usedIn` |
| the one use case a story belongs to | `story:partOfUseCase`; `uc:usedIn` for others that use it |
| who a story is for | `story:playedBy` |
| a persona a use case involves | `persona:involvedInUseCase`, or a `persona:UseCaseInvolvement` |
| a persona a use case owns | `persona:partOfUseCase` |
| the kind of an outcome | `outcome:stereotype` |
| the kind of a story | `story:hasStereoType` |
| the use case's own words on how it contributes to an outcome | `outcome:contributionDescription` on the `outcome:OutcomeRelationship` |
| what a persona does in one use case | a description, such as `rdfs:comment`, of the `persona:UseCaseInvolvement` |
| a broader outcome | `outcome:contributesTo` on the outcome |
| a broader persona, and what a persona is accountable for | `persona:isSubPersonaOf`, `persona:accountability` |
| the data element set of a data element | `data-element:inDataElementSet` |
| outcomes | `outcome:hasOutcome`, an `outcome:OutcomeRelationship`, or of a story `story:outcomeContribution` or `story:contributesTo` |
| inputs and outputs of a story | `story:input` and `story:output`, each a usage that names its data element with `data-element:dataElement`; an input is optional unless it states `story:isMandatory true` |
| a data element a use case uses | `data-element:usedInUseCase` |
| an application profile of a use case and of all beneath it | `artifact-governance#applicationProfile` on the use case |
| what a profile is a profile of | `prof:isProfileOf` on the profile |
| a standard that a use case itself conforms to | `dcterms:conformsTo` on the use case |
| who or what provides a story | `story:providedBy` on the story |
| the state of a use case or story | `lifecycle:inState`, with a `lifecycle:StateTransition` whose `lifecycle:currentState` is the state |
| the phase of a state | `lifecycle:phase` on the state |
| the datasets of a scenario | `sbe:dataset` on the state it is given and the state that follows |
| scenarios | the terms of `specification-by-example#` |

A term these ontologies no longer have, such as `uc:isPartOf` or
`story:hasPersona`, has no effect, and neither has a current one in a place
it does not have, such as `story:providedBy` on an input or `lifecycle:inState`
directly with a state. Each file that uses one is reported, with
the term that replaced it: the first 500 by name, the others as a number.

**Dependencies** come from `uc:usedIn` alone. What provides a story is shown
on the story, and does not make one use case depend on another.

### Routes

| Page | Route |
| --- | --- |
| all use cases, as a table | `/uc/` |
| a use case | `/uc/<stereotype>/<use-case>/` |
| a story | `/story/<use-case>/<story>/`, with the use case it is part of |
| an outcome | `/outcome/<stereotype>/<outcome>/`, or `/outcome/<outcome>/` without a stereotype |
| a persona | `/persona/<persona>/` |
| a data element | `/data-element/<data-element>/` |
| one part of any of them | its own route followed by `-/<part>/`, such as `/uc/<stereotype>/<use-case>/-/outcomes/` |

Each name is the `annotation:slug`, or is made from the label when there is
none, or else from the name in the IRI. A use case without a stereotype is
beneath `/uc/use-case/`. When two things want the same route, the second one,
in the order of their IRIs, gets a suffix made from its IRI.

**Outcomes** are beneath their `outcome:stereotype`, such as `/outcome/goal/`
or `/outcome/benefit/`. Define your own stereotypes as instances of
`outcome:OutcomeStereoType`, in any file. An outcome without a stereotype, or
with one whose slug is `outcome`, is directly beneath `/outcome/`. Outcomes of
different use cases often have the same name: then each one that belongs to a
single use case has the slug of that use case in front, such as
`/outcome/benefit/know-your-customer-cost-reduction/`.

### What a page shows

The page of all use cases is a table with a row for each: its name, indented
beneath the use case it is part of, its stereotype, a short description and
its number of stories, if any use case has stories. The description is the
same as
[in the PDF](#in-the-pdf), and shorter.

Use cases, stories, outcomes, personas and data elements have pages with the
same layout: a title with badges, a short description, and a
rail with its parts, each with its number. Every part has a page of its own. A
part with nothing in it shows 0 and has no page. The rail is a column beside
the content in a wide window and a strip that scrolls sideways in a narrow
one, with an arrow on each side where more parts follow. Wherever a page names
one of these things, the name is a link to its page.

| Kind | Parts after the overview |
| --- | --- |
| use case | Lifecycle, Outcomes, Personas, Stories, Scenarios, Data Elements, Workflows, Datasets, Ownership, Profiles, Dependencies, Quality |
| story | Lifecycle, Personas, Outcomes, Inputs, Outputs, Scenarios, Query, Dependencies, Files, Quality |
| outcome | Use Cases, Stories, Personas, Data Elements |
| persona | Use Cases, Stories, Outcomes, Data Elements |
| data element | Use Cases, Stories, Data Element Sets, Manifestations, Sightings |

An outcome or a persona has a page when a use case or a story names it, also
when it is a blank node, and so has a use case or a story: its address then
comes from its label or description, and is the same in every build of the same
files. A data element has one when a file declares it as a
`data-element:DataElement`, also in a website without use cases or without
their chapter. The personas and data elements of an outcome are those of the
stories that contribute to it.

The first badge is the stereotype of a use case, an outcome or a story, or the
kind of thing it is. Define your own kinds of story as instances of
`story:StoryStereoType`, in any file; a story does not need one. The next badge
is the state of its lifecycle, when the RDF states it. When the lifecycle puts
that state in a phase, the badge names the phase and has the phase's colour. Of
more than eight states the first eight have a badge, and one more counts the
others.

#### The overview

Below the description, an overview has a row for each relationship: its name and
what it means, and beside it the other things, each with a short description. A
badge gives the stereotype of a thing, or its kind where the row can have things
of any kind. A row also says why a thing is there when the RDF does, such as a
required input, or the story through which a use case involves a persona. A
relationship without anything is left out. Of more than five things a row shows
the first four, and **All N** leads to the section that lists them.

#### The sentence of a story

A story is its persona, its label and its outcomes. The overview of a story
starts with the sentence that follows from them:

> As a **Harbour master**, I want to find a free berth, so that I can achieve
> **quick departure**.

| Part | From |
| --- | --- |
| As a … | `story:playedBy` |
| I want … | the label of the story |
| so that … | `story:outcomeContribution` or `story:contributesTo` |

You do not write this sentence, and no description takes its place. What you
write in `rdfs:comment`, `annotation:markdownDescription` or another description
is a note that follows the sentence. It is optional, and says what the sentence
does not. Of several notes of one property, the page shows every one in the
language it chooses, and every one without a language. That language is English,
else none, else any. A plain text keeps its paragraphs, its lists and its other
short lines with their indentation; long lines that you wrapped in the file flow
as one paragraph.

The sentence is on every page of the story, and in the lists that say what a
story is. Its personas and outcomes are links on the pages of the story. A
persona or an outcome that the story does not name is left out, and an issue
reports it.

Every story with a label has a sentence. Its words depend on the labels:

| Part | A label that fits | Any other label |
| --- | --- | --- |
| persona | "As a Harbour master" | "In the role of Police" |
| story | "I want to find a free berth" | "I want “Access control”" |
| outcome | "so that I can achieve quick departure", "so that I can reduce the fuel used" or "so that vessels leave on time" | "so that it contributes to Better" |

- **The label of a persona** fits when it is the name of one role that can
  follow "a": "Harbour master", but not "Stevedores", "Legal" or the name of a
  person, and not an acronym with an unsure article, such as "NATO officer".
- **The label of a story** fits when it starts with a verb and says more. A verb
  that is also a noun or an adjective, as in "Order history" or "Start date",
  needs a word such as "a", "the" or "my" after it: "Start the engine". A name
  such as "Sell side analysis" or "Submit button" does not fit either. A label
  that addresses the system, such as "Show me the berths", or that starts with a
  word in capitals does not fit.
- **The label of an outcome** fits when it is a noun that can follow "achieve",
  when it starts with such a verb, or when it surely has a subject and a verb.
  "Products we are proud of" is a name, not a statement, and does not fit.
- A label with more than 240 characters does not fit, and is shortened: see
  [very long names and phrases](#very-long-names-and-phrases).
- A label in another language than English never fits, and stays as it is.

A story can say in its own words what it adds to an outcome:

```turtle
@prefix outcome: <https://ekgf.org/ontology/outcome#> .
@prefix story: <https://ekgf.org/ontology/story#> .

<urn:uuid:01a2cd9d-e5e0-7514-9ba5-338785f72e2c> story:outcomeContribution [
    a outcome:OutcomeContribution ;
    outcome:targetOutcome <urn:uuid:01a2cd9d-e5e3-7152-b849-acd9d2527698> ;
    outcome:soThat "a vessel does not wait at sea"@en
] .
```

> As a **Harbour master**, I want to find a free berth, so that a vessel does not
> wait at sea (**Quick departure**).

- The phrase follows "so that", and the outcome comes after it with its label as
  you wrote it. Leave out "so that" and the full stop: the sentence has both.
  The sentence leaves them out when they are there, and an issue reports it. The
  full stop of "etc." or "the U.S." stays.
- Start the phrase with a small letter, unless its first word is a name. The
  sentence changes the capital of a word that certainly is no name, as in "We
  wait less", and an issue reports it.
- The phrase is optional. Without it, the sentence names the outcome as above,
  which is also what `story:contributesTo` does. An outcome that a story states
  in both ways counts once.
- Give at most one phrase for each language. The page shows the English one, else
  one without a language, else any, in quotation marks. When several
  contributions name the same outcome, those in another language are left out if
  one is in English.
- The contribution can be a blank node or have an IRI. The row **Contributes to**
  shows its phrase and then its `outcome:contributionDescription`. The same text
  of several contributions is there once.

A small first letter takes the place of a capital only when the word is a common
one: "Basel III compliance" keeps its capital.

An outcome of a story has to be one of its use case or of a use case above that
one in the tree, whichever of its parents that is. An issue reports any other
outcome, and the page still shows it. Nothing is reported when one of these use
cases is not in the collected files, because its outcomes are not known then.

##### Very long names and phrases

A name or a phrase of more than 240 characters is cut in sentences, rows, lists
and issues, and ends in "… (shortened)". The overview of the thing shows the whole
text once, after **In full**, when it fits: at most 20,000 characters for one
page. A sentence names at most 12 personas and 12 outcomes and counts the others.
Of more than five phrases for one outcome it has the first four.

#### Use cases beneath a use case

The stories, outcomes, personas and data elements of a use case are listed
first. Those of the use cases beneath it follow, with the use cases that have
them; what the use case has itself is not listed again. The number in the rail
counts only its own.

One page lists at most 500 things from beneath, and fewer when the page is
full. All these lists of a website together have at most 65,536 links, or three
rows each when that is more: short lists are complete, and only the longest are
cut. Nothing that a use case has itself makes room for them. The page says how
many things it leaves out.

#### How outcomes, personas and stories stand

The numbers beside an outcome or a persona are of the stories of this use case
and of those beneath it. A story that several of them have counts once.

| Section | What each row says |
| --- | --- |
| Outcomes | who states it: this use case, its stories, the use cases beneath or the stories beneath; how far it is; the number of stories that contribute to it, and of the personas and data elements of these |
| Personas | what it does in this use case, or else its own description; who names it, in the same words; its stories here, and in the whole website; the outcomes of its stories here |
| Stories | its persona, outcome and state, and the number of its data elements and scenarios |

The page of an outcome leads to the broader outcomes that it contributes to, and
back to those that contribute to it, such as from a benefit to a goal and a
theme. Each broader outcome that a collected file describes has a page, also when
no use case states it.

**How far** an outcome is, is how many of its stories are deployed, and the
states of the others, the furthest first by its `lifecycle:order`: "2 of 6
deployed · 4 Planned". Only the deployed stories fill the bar. A story in several
states counts in the furthest, so one that is deprecated is no longer deployed.
Deployed is the state
`https://ekgf.org/lifecycle/continuous-improvement#Deployed`, whatever its label.
For stories in another lifecycle, in which that state is not, the row has the
number in each state without a bar: "1 On trial". "Not stated" means that the RDF
does not say it, and "No story yet" that no story here contributes to the
outcome.

Above the stories, checkboxes choose the rows by persona and by stereotype, and
above the outcomes by who states them and by how far they are. Two choices of
one kind show the rows that have either; choices of two kinds show the rows that
have both. They also choose among the rows from the use cases beneath. There are
none when all rows have the same value. A row that names only some of its
personas or states is found by the others too. They need JavaScript; without it, the
whole table shows.

#### Application profiles

An application profile applies to the use case that states it and to every use
case beneath it, at any depth. State it once, on the highest use case it is true
for:

```turtle
@prefix artgov: <https://ekgf.org/ontology/artifact-governance#> .
@prefix prof: <http://www.w3.org/ns/dx/prof/> .
@prefix uc: <https://ekgf.org/ontology/use-case#> .
@prefix rdfs: <http://www.w3.org/2000/01/rdf-schema#> .
@prefix ex: <https://example.org/> .

<urn:uuid:01a2cd9d-e5e7-74fa-9533-6a874441dc90> a uc:UseCase ;
    rdfs:label "Banking" ;
    artgov:applicationProfile ex:catalog-profile .
<urn:uuid:01a2cd9d-e5eb-7588-abfc-8be396c7e498> a uc:UseCase ;
    rdfs:label "Lending" ;
    uc:partOf <urn:uuid:01a2cd9d-e5e7-74fa-9533-6a874441dc90> ;
    artgov:applicationProfile ex:credit-profile .
<urn:uuid:01a2cd9d-e5ef-72ee-b59b-02c5c149eb7d> a uc:UseCase ;
    rdfs:label "Loan Approval" ;
    uc:partOf <urn:uuid:01a2cd9d-e5eb-7588-abfc-8be396c7e498> .

ex:catalog-profile a prof:Profile ; rdfs:label "Data Catalog Profile" ;
    prof:isProfileOf <https://www.w3.org/TR/vocab-dcat-3/> .
ex:credit-profile a prof:Profile ; rdfs:label "Credit Data Profile" .
```

**Profiles** of Loan Approval then has both:

| Profile | Stated by | Profile of |
| --- | --- | --- |
| Credit Data Profile | Inherited from Lending | Not stated |
| Data Catalog Profile | Inherited from Banking | vocab-dcat-3 |

- Each has its description beneath its name.
- The profiles that a use case states itself come first, with "Stated here". One
  that several use cases state is there once, with all of them.
- The number in the rail counts each profile once, inherited ones too. The row
  **Follows** of the overview has the same profiles in the same order.
- A use case with several parents inherits from all of them, also from those that
  the tree does not show it beneath. In a cycle, each use case inherits from all
  the others.
- `uc:usedIn` passes no profile on.
- A page lists the profiles that the use case states, as far as it has room, and
  at most 500 that it inherits. It says how many it leaves out.
- All these lists of a website, with those of the overviews, have at most 32,768
  links to the use cases above, counting each use case once for a list. When that
  is too few, a page still lists the profiles that the use case states and three
  that it inherits, and names the other use cases without a link.
- A profile or a standard that is a text is not shown, and is reported.

The page has the standards that the use case itself conforms to beneath, as
**Conforms to**. They are not inherited, and the number in the rail does not
count them.

#### Dependencies

A diagram has the use case in the middle. On the left is what it is part of and
what uses it, and on the right what it consists of, what it uses and its
stories. Each group has its number and at most nine links; **and N more** leads
to its table. The tables beneath have the same things with their descriptions,
and take the place of the diagram on a phone. The number in the rail counts each
thing once. A use case with several parents is in the diagram of each of them.

#### The tree

The overview of a use case draws its place in the tree: its ancestors, its
siblings, and two levels beneath it, each a link. At most 12 siblings, 10
children and 6 use cases beneath each child are drawn, and at most 6
ancestors; a **+N more** link leads to the page that lists them all.

The sidebar lists the use cases with their stereotype and the number of use
cases directly beneath each. Of more than 256 things beneath one another it
shows 100 around the current one, and **All N** leads to the page that lists
them all. On the page of a story, or of an outcome that one
use case has, that use case is the current one, and so is the use case that a
persona belongs to. Outcomes and personas that several use cases share are
directly beneath **Use cases**, and data elements beneath **Data**.

A dataset in a scenario is a link to the file that describes it as a
`dcat:Dataset`, when a use case claims that file and the repository is known.

**Lifecycle** appears with a number of states only when the use case or story
states its current one.

#### Quality

The quality of a use case is one score: the percentage in the rail. It is the
mean of two shares, over the use case and everything beneath it in the tree:

| Share | What is counted |
| --- | --- |
| Described | of each use case: a stereotype, a description, an outcome, a persona, and contents, which are stories or smaller use cases; of each story: a persona, an outcome, a stereotype, a state, an implementation and data elements |
| Tested | stories that have a scenario |

- A share with nothing to count is left out of the mean, and the page says so.
- A story that several use cases have counts once. A use case with several
  parents counts beneath the first one. The others show it as a part, with its
  own score and where it counts.
- An implementation, data elements and a scenario come after planning. They are
  asked only of a story whose state is in a later `lifecycle:phase` than the
  first one of its lifecycle, by `lifecycle:order`, and of a story that states
  no lifecycle. The page counts the stories that are not asked.
- When none of these stories is asked yet, the page says what is there already:
  "None is due yet. 1 of 2 stories already has a scenario." That does not change
  the score.
- Only what is complete has 100%, and only what has nothing has 0%.

The page then has the use cases directly beneath, the lowest score first, and
each check with its question, its number and at most twelve things that miss
it. It names fewer when the checks of a large website have more than 32,768
links together, and always says how many others there are. The score counts what the RDF states. It is not a judgement of the content,
and GraphArch does not run scenarios. The quality of a story is a list of checks
of that story alone. A story is not asked for a description: its persona, label
and outcome describe it.

A page you wrote yourself keeps its address. When `persona/analyst.md` is in
the project, the persona Analyst is published at another address, such as
`/persona/analyst-3f2a1b/`; every link leads there, and an issue names your
file. The same holds for a file at the address of one of its sections, and for
the lists of all use cases and all data elements.

A website has room for 8,192 of these pages, or fewer when its other pages
leave less room. In a project with more, the parts of its data elements are
together on the page of each data element, and then those of its outcomes, its
personas, its stories and its use cases, until the pages fit. The entries of
the rail then lead to the sections of that page. When one page each is still
too many, the last things of the largest kind have none. They are named
without a link, and an issue counts them.

### In the PDF

The website's PDF has a summary of the use cases rather than their pages: the
whole tree, each use case with its stereotype, its number of stories and a
short description, and a link to its page on the website. The description is
the plain one, the subtitle, or the first paragraph of the Markdown one,
whichever comes first and says something. The page that lists the files of
the use case dataset is on the website only as well. Of a deep tree the PDF
indents 16 levels; a use case further down names its level. The sidebar of the
website goes 64 levels down.

The links lead to the website's address when the project states it, and
otherwise to the pages beside the PDF.

Any generated page can state the same: `ga:websiteOnly true` leaves it out of
the PDF, and `ga:printedBody` gives the Markdown the PDF prints instead of
the page's own content.

### Quality issues

None of these stops the build. An issue about an [EKGID](ekgid.md) is an
error, so it fails a build with `--strict`; the pages are written all the same.

| Code | Meaning |
| --- | --- |
| `ekgid-missing` | a use case, story, persona, outcome or data element is a blank node, so it has no identifier |
| `ekgid-wrong` | its identifier is no EKGID: a UUID URN of version 7 in lower case. The message says what is wrong |
| `ekgid-duplicate` | two files define one EKGID, or it is of two kinds, such as a use case and a persona |

The other issues:

| Code | Meaning |
| --- | --- |
| `use-case-without-description` | it has no description, or one that only says to-do |
| `story-without-persona`, `story-without-outcome` | the sentence of the story leaves out who wants it, or what it is for |
| `story-unrelated-outcome` | the story contributes to an outcome that neither its use case nor a use case above it states, and all of these are collected; a use case states one with `outcome:hasOutcome` or an `outcome:OutcomeRelationship` |
| `story-unclear-contribution` | a contribution of the story does not name one outcome, or its phrase is empty, starts with "so that", starts an ordinary word with a capital, ends in a full stop, is very long, or is one of several in one language |
| `use-case-without-stereotype` | its route starts with `/uc/use-case/` |
| `use-case-unknown-stereotype` | no collected file describes the stereotype of a use case, an outcome or a story, so its name is made from its IRI |
| `use-case-unknown-profile` | no collected file describes an application profile of a use case, so its name is made from its IRI |
| `use-case-profile-as-text` | an application profile or a standard of a use case is a text and not an IRI, so no page shows it |
| `use-case-parts-on-one-page` | the website has no room for a page for each part of this kind of thing |
| `use-case-page-too-long` | the end of a page is left out, because the page is longer than 256 KiB of Markdown, or a list of everything than 1 MiB. Each part that is left out keeps its heading, and says so |
| `use-case-pages-left-out` | the website has no room for a page for each thing of this kind, or for more facts; the message counts what is left out |
| `use-case-address-taken` | a page you wrote has the address of this thing or of one of its parts, so the thing has another one |
| `data-elements-left-out` | the website has no room for every data element, or for a long value |
| `use-case-slug-collision` | another use case, story, outcome, persona or data element has the same route |
| `use-case-unknown-parent` | it is part of something no collected file defines |
| `use-case-parent-cycle`, `use-case-several-parents` | one parent is used, so that the tree stays a tree |
| `use-case-unknown-dependency` | it is used in something no collected file defines |
| `use-case-without-label` | its name is made from its IRI |
| `story-without-use-case`, `story-unknown-use-case` | the story has no page, or not in every use case it names |
| `story-several-use-cases` | it is part of more than one use case; its page is shown in the first |
| `use-case-document-link` | a link in an embedded text leads to no page or file |
| `use-case-query-missing` | an implementation names a file that is not there |
| `use-case-query-unbound` | no implementation names this query |
| `use-case-query-unnamed-implementation` | an implementation names no file and states no query |
| `use-case-document-unbound`, `use-case-document-ambiguous` | no use case or story, or several, can own this Markdown file |
| `use-case-document-unreadable` | a companion is too large or not UTF-8 |
| `use-case-packaging-contradiction` | it says it is packaged with its parent, but it is a root, has several parents, or its parent includes no parts; it is packaged alone |
| `use-case-packaging-invalid` | it states several ways of packaging, or one that is none of the three; it is packaged alone |
| `use-case-packaging-undecided` | it states no packaging and its stereotype has no default; it is packaged alone |
| `use-case-stereotype-rules-disagree` | its stereotypes, or those of its parent, do not agree on a packaging rule |
| `use-case-part-parent-elsewhere` | it is packaged with a parent that no collected file defines; it is packaged alone |
| `use-case-package-too-large` | its files and those of its included parts have more than 64 MiB; it has no package |
| `use-case-packages-not-decided` | the use cases state more than a million facts that decide packages; no package is decided |
| `original-file-too-large` | a file in a tree of use cases has more than 16 MiB; its bytes are not kept |
| `original-file-without-room` | the files of the trees have more than 512 MiB together; the bytes of this one are not kept |

## Supporting collectors

The [RDF File Collector](../collectors/rdf-files.md) retains the native use-case
assertions. [Repository scanners](../collectors/repositories.md) and the
[SPARQL Endpoint Collector](../collectors/sparql-endpoints.md) are other ways to
supply RDF. The **use-case documentation generator** then recognises explicitly typed EKGF
Use Case instances and generates their documentation and diagrams. The runnable
example below wires that generator into its publication; collecting an RDF
file alone does not select that publication workflow.

## Run the complete example

The [showcase gallery](../showcases.md) includes fictional RDF instances of
`https://ekgf.org/ontology/use-case#UseCase`. It documents actual use cases,
rather than the classes and properties defining the Use Case Ontology.

```sh
cargo run --example publish_showcase -- --use-cases
cargo nextest run --test documentation -E 'test(taxonomy_use_case_showcases::)'
```

The output root is `output/pdf/grapharch-use-cases`: `website/index.html`,
`review/document.pdf`, and `documentation.nq`. The fixture lives in
[examples/use-cases](https://github.com/EKGF/grapharch/tree/main/examples/use-cases).
These source files are original example data, not a migration of EKG Catalog.
The new showcase runner requires a source build containing these changes;
it is newer than the 0.1.0 binary release.

## Semantic relationships

The RDF-file collector retains native assertions. The reusable use-case documentation generator discovers explicit `ekg-use-case:UseCase` instances from a
pinned collected revision and emits fragments and SVG assets into the KG.
Renderers read the resolved plan, generated fragments, and retained assets.
They never reopen the source RDF or invoke Python to draw diagrams.

- `partOf` is ownership, with zero or one parent per documented use case.
  Multiple independent roots are supported; no synthetic root is added.
- `usedIn` is reuse and may link a reusable use case to multiple consumers.
  It is not converted into ownership.
- Stereotypes, personas, outcomes, and concepts retain their source identities,
  labels, and supplied descriptions in reference tables.

English labels and source descriptions are required. The EKGF
`markdownDescription` annotation is supported. Of two labels or comments in
English the first in alphabetical order is used, and a `text-stated-twice` warning
names both. Missing text, dangling ownership/reuse endpoints, multiple ownership parents, and ownership
cycles are hard errors. There is no ontology reasoning or implicit import fetch.
The initial bounded implementation supports 4096 cases, 65536 ownership/reuse
edges, a 16 MiB topology index, ownership depth 32, and up to 128 distinct nodes
in one diagram neighborhood. Descriptions are read one use case at a time.

## Neighborhood diagrams

Each use case has a vector diagram showing ancestors, ownership siblings,
children and grandchildren, plus reuse context where applicable. Children are
sorted by source label. Only the active use case is boxed; ownership lines are
solid and reuse lines dashed. Diagram labels use embedded font metrics.

The diagram is a retained static image; accompanying relationship links provide
navigation between use cases. SVGs contain no active scripts or external image
references. HTML, Typst/PDF, and exported-KG restoration use the same retained
bytes. Retired use cases lose their active generated contributions while
historical snapshots remain available.

The layout is independently implemented in Rust, using the old
[EKG Catalog diagram rules](https://github.com/EKGF/catalog/blob/main/DIAGRAMS.md)
as a presentation reference. No catalog content or Python code is copied.

The example-specific runner wires a reader target and a PDF target to generated
fragments, as the other executable examples do. The documentation generator is reusable;
this does not add a general `build-use-cases` CLI command or a complete
persona/story/workflow documentation engine.

## Authored use-case pages

A documentation project can own its use cases as Markdown pages instead of
maintaining a second RDF copy. Add a specialized source collector:

```turtle
@prefix ga: <https://ekgf.org/ontology/grapharch#> .

<urn:catalog> ga:collector <urn:catalog:use-cases> .
<urn:catalog:use-cases> a ga:CollectorUse ;
    ga:collectorType ga:AuthoredUseCasesCollector ;
    ga:source "docs/use-case" .
```

The source path is relative to the project root and must be inside the project's
content directory. Each Markdown file becomes an independently collected use
case; the subtree's `index.md` remains an ordinary overview page. Nested
`index.md` files identify their containing use case, while `identity.md`
identifies `identity` beneath its containing directory.

```markdown
---
title: Customer identity
summary: Verify a customer's **identity** and supporting evidence.
ekgid: urn:uuid:01a2cd9d-e5f2-772f-82cb-54e733ec1639
is-part-of:
  - ..
is-used-in:
  - /fraud-detection
---

The existing explanation stays here.
```

Titles and summaries are source-owned and required. Summaries retain Markdown
formatting. `ekgid` states the [EKGID](ekgid.md) of the use case, which
`grapharch ekgid` prints; it identifies the use case in the documentation
graph. A page without one, or with a value that is no EKGID, is an
`ekgid-missing` or `ekgid-wrong` error that names the page. The page is
published with its relationships all the same, and its use case then has an
identifier that GraphArch made of its place in the project. Ownership accepts zero or one parent; `[]` explicitly declares an
independent root. An omitted ownership field means the containing use case for
nested cases, or an independent root at the subtree's top level. An omitted
reuse field means no asserted reuse.

`..` selects the containing use case, `/fraud-detection` selects a use case from
the configured subtree root, and other relative paths resolve from the current
use-case identity.

One mistake costs only what it is about, and is a quality issue that names the
file and the reason; `--strict` still fails:

- A page that is not a valid use case, for example without a title or summary,
  with several ownership parents, or with the same identity as another file,
  gets no relationships and no other page relates to it. Its own text remains
  an ordinary page of the website when it can be read. Of two files with the
  same website address, such as `a.md` and `a/index.md`, one is published, as on
  [any website](../collectors/markdown-files.md#two-files-with-one-address).
- A relation to a use case that is missing or left out is not shown. The page
  that states it is.
- Of an ownership cycle, one use case is shown without its parent.

GraphArch retains these facts using the EKGF Use Case Ontology, then adds a
**Use-case relationships** topic to each existing page. It contains a native
SVG diagram with clickable node labels, the source summary, and links to
ownership and reuse neighbors. Diagram links use the retained page routes and
the publication's strict link resolver, so deployment beneath a site prefix
preserves navigation; PDF retains the static vector diagram and text links.
The authored page body and existing topic order remain intact; no duplicate
reference pages or generated source files are created. HTML and PDF rendering
use the pinned documentation graph, even after the source tree is removed.

Collection supports up to 256 use-case pages in a subtree, 1024 filesystem
entries, and 64 explicit reuse references per page. Existing native topology
and diagram budgets also apply. Hidden and underscore-prefixed entries are
excluded; symbolic links are reported and not followed, and paths escaping the
source root are rejected.
