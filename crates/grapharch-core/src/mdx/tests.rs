//! MDX pages of a harbour, and pages made to break the reader.
use super::{ComponentUse, MdxPage, NamesOn, Problem, SiteNames};

fn read(body: &str) -> MdxPage {
    MdxPage::read(body, 0, NamesOn::default()).unwrap()
}

/// The Markdown of `body` without its blank lines.
fn lines(body: &str) -> Vec<String> {
    read(body)
        .markdown
        .lines()
        .filter(|line| !line.trim().is_empty())
        .map(str::to_owned)
        .collect()
}

#[test]
fn markdown_is_unchanged() {
    for body in [
        "# Quay\n\nA *berth* < 3 m, or {#not a name.\n",
        "| Ship | Berth |\n| --- | --- |\n| `<Ship/>` | 3 |\n",
        "See <https://example.org/a?b=c> and <harbour@example.org>.\n",
        "## Tides {#tides}\n\nExports or imports: export the ship.\n",
        "Line one\\\nline two \\<Ship\\>\r\n\r\nNext.\r\n",
        "",
    ] {
        let page = read(body);
        assert_eq!(page.markdown, body);
        assert!(page.components.is_empty() && page.problems.is_empty());
    }
}

#[test]
fn code_is_never_read_as_jsx() {
    for code in [
        "```jsx\n<Ship name=\"a\">{x}</Ship>\nimport a from 'b'\n```\n",
        "~~~\n{/* kept */}\n```\n<Ship>\n~~~\n",
        "````md\n```mermaid\ngraph LR; A{x} --> B\n```\n````\n",
        "```mermaid\ngraph LR\n  A{Is it <Ship>?} -->|{yes}| B\n```\n",
        "- Item\n\n  ```ts\n  const a = <T,>(x: T) => { return x }\n  ```\n",
        "> ```\n> <Ship>\n> ```\n",
        "Call `f({a: 1})`, ``<Ship ` />`` and `a\n<b>{c}`.\n",
        "$$\n\\frac{a}{b} < {c}\n$$\n",
        "So $\\frac{a}{b}$ and $${x}$$.\n",
        "```\n<Ship>{never closed\n",
    ] {
        let page = read(code);
        assert_eq!(page.markdown, code);
        assert!(page.problems.is_empty(), "{:?}", page.problems);
        // Nor is it changed within a component, but for its indentation.
        let inside = read(&format!("<Ship>\n\n{code}\n</Ship>\n")).markdown;
        assert!(
            inside.contains(code.trim_end()),
            "{inside:?} lost {code:?}"
        );
    }
}

#[test]
fn javascript_and_comments_are_left_out() {
    let body = "import Ship from './ship'\nimport { a } from \"b\"\n\nexport \
                const tide = {\n  high: 1,\n\n  low: 2,\n}\n\n# Quay {/* a \
                {nested} note */}\n\n{/* whole\nlines */}\n\nMoor{' '}here, \
                {\"at *noon*\"}.\n";
    assert_eq!(lines(body), [
        "# Quay ",
        "Moor here, at \\*noon\\*."
    ]);
    let page = read("At {props.time * 2} we sail.\n");
    assert_eq!(page.markdown, "At ` props.time * 2 ` we sail.\n");
    assert_eq!(page.problems, [Problem {
        line: 1,
        text: "an expression is not evaluated".into(),
    }]);
}

#[test]
fn unknown_components_keep_their_content_and_reader_text() {
    let body = "<Berth\n  title=\"North & quay\"\n  summary='For \
                *large* ships'\n  id=\"b-1\"\n  className=\"wide\"\n  \
                depth={12}\n>\n    ## Rules\n\n    - Moor <Rope name=\"bow \
                line\" /> first\n\n    <Inner>\n      Deep **text**.\n    \
                </Inner>\n</Berth>\n";
    assert_eq!(lines(body), [
        "**North & quay**",
        "For \\*large\\* ships",
        "## Rules",
        "- Moor bow line first",
        "Deep **text**.",
    ]);
    let page = read(body);
    let berth = &page.components[0];
    assert_eq!((berth.name.as_str(), berth.uses), ("Berth", 1));
    assert_eq!(
        berth.hidden.iter().map(String::as_str).collect::<Vec<_>>(),
        ["depth", "id"]
    );
    assert_eq!(page.components.len(), 3);
}

#[test]
fn links_images_and_identities_are_shown() {
    for (body, shown) in [
        (
            "See <Card title=\"Map\" href=\"/map\" />.",
            "See [Map](</map>).",
        ),
        (
            "See <Card to=\"../map.mdx\" />.",
            "See [../map.mdx](<../map.mdx>).",
        ),
        (
            "A <Photo src=\"a b.png\" alt=\"Quay\" />.",
            "A ![Quay](<a b.png>).",
        ),
        (
            "On <Order id=\"B-7\" />, <Order number={12} />.",
            "On B-7, 12.",
        ),
        ("| <Order id=\"B-7\" /> |", "| B-7 |"),
        ("- <Order id=\"B-7\" />", "- B-7"),
        (
            "A <X href=\"javascript:run()\" title=\"b\" />.",
            "A b.",
        ),
        (
            "A <X href=\"JavaScript&#58;x\" src=\"data:a\" />.",
            "A .",
        ),
        ("A <X href=\"javascript&#x3a;x\" />.", "A ."),
        // Decoded once, so what Markdown reads is the text of a reference.
        (
            "A <X href=\"javascript&amp;#58;x\" title=\"b\" />.",
            "A [b](<javascript&amp;#58;x>).",
        ),
        (
            "A <X href=\"/a?b=1&c=é&eacute;\" title=\"b\" />.",
            "A [b](</a?b=1&amp;c=é&amp;eacute;>).",
        ),
    ] {
        assert_eq!(read(body).markdown, shown);
    }
    let page = read("On <Order id=\"B-7\" state=\"open\" />.");
    assert_eq!(page.components, [ComponentUse {
        name:   "Order".into(),
        uses:   1,
        hidden: ["state".to_owned()].into(),
    }]);
    // So does one on a line of its own within a paragraph.
    let page = read("Moor (see\n  <Order id=\"B-7\" />\n  first).\n");
    assert_eq!(page.markdown, "Moor (see\n  B-7\n  first).\n");
    // A component that is a block of its own shows none.
    let page = read("<Order id=\"B-7\" />\n");
    assert_eq!(page.markdown.trim(), "");
    assert!(page.components[0].hidden.contains("id"));
}

#[tokio::test]
async fn references_lead_to_the_block_with_their_id() {
    let quay = "<Berth id=\"B-7\" \
                title=\"North\">\n\nDeep.\n\n</Berth>\n\n<Berth \
                id=\"B-8\">\n\nShallow.\n\n</Berth>\n\n<Berth \
                id=\"B-9\">\n\nUnseen.\n\n</Berth>\n";
    let rules = "On <Berth id=\"B-7\" />, <Berth id=\"B-8\" /> and <Berth \
                 id=\"B-0\" />.\n\n[Not <Berth id=\"B-7\" /> twice](a.md) but \
                 \\[<Berth id=\"B-7\" />.\n";
    let root = tempfile::tempdir().unwrap();
    let files = [("a/quay.mdx", quay), ("rules.mdx", rules)];
    async_fs_io::ensure_dir(root.path().join("a"))
        .await
        .unwrap();
    for (path, text) in files {
        async_fs_io::write_bytes(root.path().join(path), text.as_bytes())
            .await
            .unwrap();
    }
    let paths = files.map(|(path, _)| root.path().join(path));
    let names = SiteNames::read(root.path(), &paths).await.unwrap();
    let page = MdxPage::read(rules, 0, names.on("rules.mdx")).unwrap();
    assert_eq!(
        page.markdown,
        "On [B-7](<a/quay.mdx#B-7>), [B-8](<a/quay.mdx#B-8>) and B-0.\n\n[Not \
         B-7 twice](a.md) but \\[[B-7](<a/quay.mdx#B-7>).\n"
    );
    let page = MdxPage::read(quay, 0, names.on("a/quay.mdx")).unwrap();
    let shown: Vec<_> = page
        .markdown
        .lines()
        .filter(|line| !line.is_empty())
        .collect();
    assert_eq!(shown, [
        "[](urn:grapharch:anchor:B-7)[](urn:grapharch:anchor:b-7--north)**B-7*\
         * — **North**",
        "Deep.",
        "[](urn:grapharch:anchor:B-8)**B-8**",
        "Shallow.",
        // No reader sees this id, but a link to it works.
        "[](urn:grapharch:anchor:B-9)",
        "Unseen.",
    ]);
    assert!(page.components[0].hidden.is_empty());
}

#[test]
fn callouts_and_details_become_native_ones() {
    let body = "<Warning title=\"Low tide\">\n  Mind the `<gap>`.\n\n  \
                <details open>\n    <summary>More *here*</summary>\n    \
                Text.\n  </details>\n</Warning>\n\n<Note>One line.</Note>\n";
    let markdown = read(body).markdown;
    for part in [
        "{\"kind\":\"admonition\",\"category\":\"warning\",\"title\":\"Low \
         tide\",\"collapsible\":false,\"expanded\":true}",
        "\nMind the `<gap>`.\n",
        "\"title\":\"More here\",\"collapsible\":true,\"expanded\":true",
        "\nText.\n",
        "\"category\":\"note\",\"title\":\"Note\"",
        "\nOne line.\n",
    ] {
        assert!(
            markdown.contains(part),
            "{part} is not in {markdown}"
        );
    }
    assert_eq!(markdown.matches("{\"kind\":\"end\"}").count(), 3);
    assert!(read(body).components.is_empty());
}

#[test]
fn what_is_no_jsx_stays_as_text_with_its_line() {
    let page = MdxPage::read(
        "# A\r\n\r\nHolds a Vec<Ship> here.\r\n\r\n</Quay> and <Moor a=>.\r\n",
        4,
        NamesOn::default(),
    )
    .unwrap();
    assert_eq!(
        page.markdown,
        "# A\r\n\r\nHolds a Vec&lt;Ship> here.\r\n\r\n&lt;/Quay> and <Moor \
         a=>.\r\n"
    );
    assert_eq!(
        page.problems
            .iter()
            .map(|problem| (problem.line, problem.text.as_str()))
            .collect::<Vec<_>>(),
        [(7, "<Ship> has no end tag"), (9, "</Quay> ends nothing")]
    );
}

#[test]
fn imported_pages_are_told_from_other_components() {
    let page = read("import Rules from './_rules.mdx'\n\n<Rules />\n");
    assert!(page.components.is_empty());
    assert_eq!(page.problems[0].line, 3);
    assert!(page.problems[0].text.contains("stands for another page"));
}

#[test]
fn line_ends_do_not_matter() {
    for body in [
        "<Note>\n\n- a\n\n  <Tip>\n  b\n  </Tip>\n\n</Note>\n",
        "import a from 'b'\n\n<Quay title=\"x\">\ntext\n</Quay>\n",
    ] {
        let windows = read(&body.replace('\n', "\r\n")).markdown;
        assert_eq!(windows.replace('\r', ""), read(body).markdown);
    }
}

/// A generator of numbers that is the same on every run.
struct Numbers(u64);

impl Numbers {
    fn below(&mut self, limit: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 % limit as u64) as usize
    }
}

const PARTS: [&str; 44] = [
    "<",
    ">",
    "/",
    "</",
    "/>",
    "{",
    "}",
    "{/*",
    "*/}",
    "`",
    "``",
    "```",
    "~~~",
    "\n",
    "\n\n",
    "\r\n",
    " ",
    "    ",
    "\t",
    "- ",
    "> ",
    "1. ",
    "|",
    "$",
    "$$",
    "\\",
    "'",
    "\"",
    "=",
    "a",
    "é",
    "😀",
    "Note",
    "<Note>",
    "</Note>",
    "<Ship id=\"a\" />",
    "<Ship>",
    "</Ship>",
    "<details>",
    "<summary>",
    "</summary>",
    "</details>",
    "import a from 'b'",
    "export const a = {",
];

#[test]
fn no_page_breaks_the_reader() {
    let mut numbers = Numbers(0x9e37_79b9_7f4a_7c15);
    for _ in 0..20_000 {
        let mut body = String::new();
        for _ in 0..numbers.below(40) {
            body.push_str(PARTS[numbers.below(PARTS.len())]);
        }
        let page = read(&body);
        assert!(
            page.markdown.len() <= body.len() * 40 + 1024,
            "{body:?} grows to {} bytes",
            page.markdown.len()
        );
    }
}

/// How long reading `length` bytes of `part`, again and again, takes.
fn reading_time(part: &str, length: usize) -> std::time::Duration {
    let body = part.repeat(length / part.len());
    let start = std::time::Instant::now();
    let page = read(&body);
    let elapsed = start.elapsed();
    assert!(
        page.markdown.len() <= 64 * 1024 * 1024,
        "{part:?}"
    );
    elapsed
}

/// The time to read a page grows with its length: every page here is made of
/// one part again and again, of which the worst case would be quadratic.
///
/// Many searches of the standard library do the reading, so this cannot count
/// steps. It times two lengths right after each other instead, and one pair
/// in proportion is enough: load on the machine comes and goes, a quadratic
/// scan stays.
#[test]
fn a_long_page_takes_no_longer_than_its_length_allows() {
    const PAIRS: usize = 10;
    for part in [
        "<",
        "<A ",
        "<A b=\"",
        "<A b='",
        "{",
        "{'",
        "{`",
        "{/*",
        "`",
        "` ",
        "$a ",
        "$",
        "<!--",
        "<a:",
        "<A>",
        "</A>",
        "<A/>",
        "<A>\n",
        "  <A>\n",
        "\n<Note>",
        "<details><summary>",
        "export const a = {\n\n",
        "- ",
        "> ",
        "```\n",
        "é<",
        "\\",
        "''{",
        "a\n\nimport {\n\n",
    ] {
        let mut pairs = Vec::new(); // bounded: PAIRS.
        // Sixteen times the length: a quadratic scan takes 256 times as long.
        let linear = (0..PAIRS).any(|_| {
            let short = reading_time(part, 4 * 1024);
            let long = reading_time(part, 64 * 1024);
            pairs.push((short, long));
            long < short * 64
        });
        assert!(linear, "{part:?}: {pairs:?}");
    }
}
