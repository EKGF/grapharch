//! Documents made to be slow to read: every syntax must reach the end of
//! one, or refuse it, in time that grows with its size only.
use {
    super::*,
    std::{
        num::NonZeroUsize,
        pin::Pin,
        task::{Context, Poll},
        time::{Duration, Instant},
    },
    tokio::io::{AsyncRead, ReadBuf},
};

const BASE: &str = "https://example.org/doc";
/// Repetitions of the part that a shape repeats.
const REPEATS: usize = 200_000;
/// Bytes that reach the codec at a time, as from a slow connection.
const PIECE: usize = 64;
/// Bytes of one long token. Scanning it again from its start after each
/// piece would look at 500 GB.
const TOKEN: usize = 8 << 20;
/// Far more than a linear read needs, also in a debug build on a busy
/// machine, and far less than a quadratic one takes.
const LIMIT: Duration = Duration::from_secs(30);

/// Gives at most [`PIECE`] bytes to each read. A `BufReader` does not: it
/// passes a read larger than its buffer on to its source.
struct Pieces<'a>(&'a [u8]);

impl AsyncRead for Pieces<'_> {
    fn poll_read(
        mut self: Pin<&mut Self>,
        _: &mut Context<'_>,
        buffer: &mut ReadBuf<'_>,
    ) -> Poll<std::io::Result<()>> {
        let size = PIECE.min(self.0.len()).min(buffer.remaining());
        let (now, rest) = self.0.split_at(size);
        buffer.put_slice(now);
        self.0 = rest;
        Poll::Ready(Ok(()))
    }
}

/// One document that is slow to read for a careless reader.
struct Hostile {
    name:   &'static str,
    syntax: RdfSyntax,
    text:   String,
}

impl Hostile {
    /// A document that repeats `part` between `head` and `tail`.
    fn repeating(
        name: &'static str,
        syntax: RdfSyntax,
        [head, part, tail]: [&str; 3],
    ) -> Self {
        let text = format!("{head}{}{tail}", part.repeat(REPEATS));
        Self { name, syntax, text }
    }

    /// Read the document to its end or to the codec's refusal, and return
    /// the number of its statements, or `None` if it was refused.
    async fn check(&self) -> Option<usize> {
        let started = Instant::now();
        let mut reader = QuadReader::new(
            Pieces(self.text.as_bytes()),
            self.syntax,
            BASE,
            ReadBounds::for_document(
                NonZeroUsize::new(self.text.len()).unwrap(),
            ),
        )
        .unwrap();
        let mut statements = Some(0);
        loop {
            let next = reader.next_quad().await;
            let elapsed = started.elapsed();
            assert!(
                elapsed < LIMIT,
                "{:?}, {}: {elapsed:?}",
                self.syntax,
                self.name
            );
            match next {
                Ok(Some(_)) => statements = statements.map(|count| count + 1),
                Ok(None) => return statements,
                Err(_) => return None,
            }
        }
    }
}

macro_rules! reads_in_time {
    ($($test:ident: $syntax:ident { $($name:literal: $parts:expr,)+ })+) => {$(
        #[tokio::test]
        async fn $test() {
            $(
                Hostile::repeating($name, RdfSyntax::$syntax, $parts)
                    .check()
                    .await;
            )+
        }
    )+};
}

reads_in_time! {
    ntriples_are_read_in_time: NTriples {
        "a long literal": ["<urn:s> <urn:p> \"", "abcdefgh", "\" .\n"],
        "an endless literal": ["<urn:s> <urn:p> \"", "abcdefgh", ""],
        "escapes": ["<urn:s> <urn:p> \"", "\\u0041", "\" .\n"],
        "nested triple terms":
            ["<urn:s> <urn:p> ", "<<( <urn:s> <urn:p> ", ""],
    }
    nquads_are_read_in_time: NQuads {
        "an endless IRI": ["<urn:s> <urn:p> <urn:", "abcdefgh", ""],
        "blank lines": ["", "\n\n", "<urn:s> <urn:p> <urn:o> .\n"],
    }
    turtle_is_read_in_time: Turtle {
        "a long literal": ["<urn:s> <urn:p> \"\"\"", "abc\"\"d\n", "\"\"\" ."],
        "an endless literal": ["<urn:s> <urn:p> \"\"\"", "abc\"\"d\n", ""],
        "an endless name": ["@prefix e: <urn:e> . e:s e:p e:", "a.b", ""],
        "an endless comment": ["#", "abcdefgh", ""],
        "comments": ["", "#\n", "<urn:s> <urn:p> <urn:o> ."],
        "a long collection": ["<urn:s> <urn:p> (", "1 ", ") ."],
        "nested collections": ["<urn:s> <urn:p> ", "(", ""],
        "nested nodes": ["<urn:s> <urn:p> ", "[ <urn:p> ", ""],
        "objects": ["<urn:s> <urn:p> 1", ", 1", " ."],
        "a long number": ["<urn:s> <urn:p> ", "12345678", " ."],
    }
    trig_is_read_in_time: TriG {
        "graphs": ["", "<urn:g> {} ", ""],
        "nested graphs": ["", "{", ""],
        "a prefix declared again": ["", "@prefix e: <urn:e> .\n", ""],
    }
    n3_is_read_in_time: N3 {
        "an endless literal": ["<urn:s> <urn:p> \"\"\"", "abc\"\"d\n", ""],
        "nested collections": ["<urn:s> <urn:p> ", "(", ""],
        "nested nodes": ["<urn:s> <urn:p> ", "[ <urn:p> ", ""],
        "a path": ["<urn:s>", "!<urn:p>", " <urn:p> <urn:o> ."],
    }
    rdf_xml_is_read_in_time: RdfXml {
        "a long literal": [
            "<r:RDF xmlns:r='http://www.w3.org/1999/02/22-rdf-syntax-ns#' \
             xmlns:e='urn:e#'><r:Description><e:p>",
            "a&amp;b",
            "</e:p></r:Description></r:RDF>",
        ],
        "an endless attribute": ["<r:RDF xmlns:r='", "abcdefgh", ""],
        "an endless comment": ["<!--", "a-b ", ""],
        "nested elements": [
            "<r:RDF xmlns:r='http://www.w3.org/1999/02/22-rdf-syntax-ns#' \
             xmlns:e='urn:e#'>",
            "<e:C><e:p>",
            "",
        ],
        "nested XML in a literal": [
            "<r:RDF xmlns:r='http://www.w3.org/1999/02/22-rdf-syntax-ns#' \
             xmlns:e='urn:e#'><r:Description>\
             <e:p r:parseType='Literal'>",
            "<a>",
            "",
        ],
        "items": [
            "<r:RDF xmlns:r='http://www.w3.org/1999/02/22-rdf-syntax-ns#' \
             xmlns:e='urn:e#'><r:Bag>",
            "<r:li>a</r:li>",
            "</r:Bag></r:RDF>",
        ],
    }
    json_ld_is_read_in_time: JsonLd {
        "a long literal": ["{\"urn:p\": \"", "abc\\n", "\"}"],
        "an endless literal": ["{\"urn:p\": \"", "abc\\n", ""],
        "nested arrays": ["{\"urn:p\": ", "[", ""],
        "nested nodes": ["", "{\"urn:p\": ", ""],
        "white space": ["{", " \n", "\"urn:p\": 1}"],
        "values": ["{\"urn:p\": [1", ", 1", "]}"],
        "contexts": ["{\"@context\": [{}", ", {\"e\": \"urn:e\"}", "]}"],
    }
    html_is_read_in_time: HtmlRdfa {
        "an endless attribute": ["<p property='", "abcdefgh", ""],
        "an endless comment": ["<!--", "a-b ", ""],
        "nested elements": ["<div about='urn:s'>", "<b>", ""],
        "nested literals":
            ["<div about='urn:s'>", "<b property='urn:p'>a", ""],
        "elements never opened": ["<div about='urn:s'>", "</b>", ""],
        "properties": ["<p about='urn:s' property='", "urn:p ", "'>a</p>"],
    }
    xhtml_is_read_in_time: XhtmlRdfa {
        "nested elements": [
            "<html xmlns='http://www.w3.org/1999/xhtml'><body>",
            "<b property='urn:p'>a",
            "",
        ],
        "a long literal": [
            "<html xmlns='http://www.w3.org/1999/xhtml'><body>\
             <p about='urn:s' property='urn:p'>",
            "a&amp;b",
            "</p></body></html>",
        ],
    }
}

#[tokio::test]
async fn a_long_token_in_small_pieces_is_read_in_time() {
    let long = "x".repeat(TOKEN);
    for (name, text) in [
        (
            "a literal",
            format!("<urn:s> <urn:p> \"{long}\" ."),
        ),
        (
            "an IRI",
            format!("<urn:s> <urn:p> <urn:{long}> ."),
        ),
    ] {
        for syntax in [
            RdfSyntax::NTriples,
            RdfSyntax::NQuads,
            RdfSyntax::Turtle,
            RdfSyntax::TriG,
            RdfSyntax::N3,
        ] {
            let hostile = Hostile { name, syntax, text: text.clone() };
            assert_eq!(
                hostile.check().await,
                Some(1),
                "{syntax:?}, {name}"
            );
        }
    }
}

/// `count` items made by `item`, with commas between them.
fn listed(count: usize, item: impl Fn(usize) -> String) -> String {
    (0..count).map(item).collect::<Vec<_>>().join(",")
}

/// Without a limit on their work, small documents make the reader define
/// millions of terms.
#[tokio::test]
async fn json_ld_contexts_are_applied_in_time() {
    let terms = listed(4_000, |term| format!(r#""t{term}":"urn:{term}""#));
    let nodes = listed(4_000, |node| {
        format!(r#"{{"@context":{{"x":"urn:{node}"}},"p":{{"t1":1}}}}"#)
    });
    let open = format!(
        r#"{{"@context":{{"@vocab":"{}"}},"urn:p":"#,
        "v".repeat(500)
    );
    for (name, text) in [
        (
            "a large context applied by many nodes",
            format!(
                r#"{{"@context":{{"p":{{"@id":"urn:p","@context":{{{terms}}}}}}},"@graph":[{nodes}]}}"#
            ),
        ),
        (
            "vocabularies that continue one another",
            format!(
                r#"{{"@context":{{"@vocab":"urn:"}},"urn:q":{}1{}}}"#,
                open.repeat(60),
                "}".repeat(60)
            ),
        ),
    ] {
        Hostile { name, syntax: RdfSyntax::JsonLd, text }
            .check()
            .await;
    }
}

#[tokio::test]
async fn markup_with_many_attributes_is_read_in_time() {
    let attributes: String =
        (0..REPEATS).map(|index| format!(" a{index}=''")).collect();
    let prefixes: String = (0..REPEATS)
        .map(|index| format!("p{index}: urn:x "))
        .collect();
    for (name, syntax, text) in [
        (
            "attributes",
            RdfSyntax::HtmlRdfa,
            format!("<p{attributes}>"),
        ),
        (
            "attributes",
            RdfSyntax::XhtmlRdfa,
            format!("<p{attributes}/>"),
        ),
        (
            "attributes",
            RdfSyntax::RdfXml,
            format!("<p{attributes}/>"),
        ),
        (
            "prefixes",
            RdfSyntax::HtmlRdfa,
            format!("<p prefix='{prefixes}'>"),
        ),
        (
            "prefixes",
            RdfSyntax::XhtmlRdfa,
            format!("<p prefix='{prefixes}'/>"),
        ),
    ] {
        Hostile { name, syntax, text }.check().await;
    }
}
