use super::MarkdownNotation;

fn standard(source: &str) -> String {
    MarkdownNotation::Standard.normalize(source).unwrap()
}

#[test]
fn notations_become_elements() {
    for (source, expected) in [
        ("a ==b **c**== d", "a <mark>b **c**</mark> d"),
        (
            "(==b==), ==c==.",
            "(<mark>b</mark>), <mark>c</mark>.",
        ),
        ("==two\nlines==", "<mark>two\nlines</mark>"),
        ("^^b^^", "<ins>b</ins>"),
        (
            "H~2~O, C~6~H~12~O~6~",
            "H<sub>2</sub>O, C<sub>6</sub>H<sub>12</sub>O<sub>6</sub>",
        ),
        (
            "x^2^ and (a)^n+1^.",
            "x<sup>2</sup> and (a)<sup>n+1</sup>.",
        ),
        ("CO~2~ is", "CO<sub>2</sub> is"),
        ("++ctrl+c++", "<kbd>Ctrl</kbd>+<kbd>C</kbd>"),
        (
            "Press ++enter++ or ++f5++.",
            "Press <kbd>Enter</kbd> or <kbd>F5</kbd>.",
        ),
        (
            "{++a++}{--b--}{==c==}{>>d<<}",
            "<ins>a</ins><del>b</del><mark>c</mark><span \
             class=\"ga-remark\">d</span>",
        ),
        (
            "x {~~old~>new~~} y",
            "x <del>old</del><ins>new</ins> y",
        ),
        (
            ":smile: a",
            "<g-emoji alias=\"smile\">😄</g-emoji> a",
        ),
        (
            "| ==a== | x^2^ |\n| --- | --- |\n| H~2~O | b |\n",
            "| <mark>a</mark> | x<sup>2</sup> |\n| --- | --- |\n| \
             H<sub>2</sub>O | b |\n",
        ),
    ] {
        assert_eq!(standard(source), expected, "{source}");
    }
}

#[test]
fn ordinary_text_stays_as_it_is() {
    for source in [
        "a == b and c == d; x==y, z==w",
        "if a ==b then",
        "a === b ==> c <== d",
        "\"5\"^^xsd:integer and \"6\"^^xsd:integer",
        "<urn:x:a>^^<urn:x:b>",
        "C++ and c++, i++ and ++i, ++i++ or a++b++c",
        "~/a and ~/b, about ~5 to ~10, ~~gone~~, ~gone~",
        "HEAD~1 and HEAD~2, HEAD^ and HEAD^^, 2^10^3, a^b^c, a~b~c",
        "10:30:45, a:smile:b, ::smile::, ex:book:one, :no-such-name:",
        "`==a== H~2~O x^2^ ++ctrl+c++ :smile: https://a.example`",
        "```\n==a== H~2~O :smile: https://a.example {#id}\n```",
        "    ==a== https://a.example",
        "$x^2^$ and $$ a ==b== c $$ and \\(H~2~O\\)",
        "[==a==](https://a.example/==b==/:smile:/x^2^)",
        "![==a==](b.svg)",
        "<https://a.example/==b==>",
        "\\==a== and \\:smile:",
        "{{-- a comment --}} and {{!-- another --}}",
        "[a]: https://a.example/==b==\n",
        "*[HTML]: see x^2^ at https://a.example\n",
        "## Sets {1, 2}\n",
        "## The {name} part\n",
        "Text\n:material-run: Run\n",
        "Note: a\n\nb: c\n",
        "<div>==a== https://a.example</div>\n",
        "<a href=\"https://a.example/x\">https://a.example/x</a>",
        "<A HREF='b.md'>==b== :smile:</A>",
        "git@a.example:b/c.git, http://localhost:8080, \"https://a.example\"",
        "https://a.example/{id}/x and a@b and @name",
    ] {
        assert_eq!(standard(source), source, "{source}");
    }
}

#[test]
fn bare_addresses_become_links() {
    for (source, expected) in [
        (
            "See https://a.example/b_c?d=e.",
            "See <https://a.example/b_c?d=e>.",
        ),
        (
            "(https://a.example/b_(c))",
            "(<https://a.example/b_(c)>)",
        ),
        (
            "www.a.example, ok",
            "[www.a.example](https://www.a.example), ok",
        ),
        (
            "me@a.example.",
            "[me@a.example](mailto:me@a.example).",
        ),
        (
            "a_b@c.example",
            "[a\\_b@c.example](mailto:a_b@c.example)",
        ),
        ("**https://a.example**", "**<https://a.example>**"),
        (
            "==https://a.example/x==",
            "<mark><https://a.example/x></mark>",
        ),
        (
            "https://a.example/a==b==c",
            "<https://a.example/a==b==c>",
        ),
    ] {
        assert_eq!(standard(source), expected, "{source}");
    }
}

#[test]
fn a_heading_has_the_name_that_its_author_gives() {
    let anchor = |name: &str| format!("[](urn:grapharch:anchor:{name})");
    for (source, name) in [
        ("## Berths {#quay-1}\n", "quay-1"),
        ("## Berths {: #quay-1 .wide }\n", "quay-1"),
        ("## Berths {#quay-1} ##\n", "quay-1"),
        ("Berths {#quay-1}\n---\n", "quay-1"),
    ] {
        let expected = format!("Berths{}", anchor(name));
        let named = standard(source);
        assert!(named.contains(&expected), "{source} {named}");
        assert!(!named.contains('{'), "{named}");
    }
    assert_eq!(standard("## Berths {#berths}\n"), "## Berths\n");
    assert_eq!(
        standard("## :tada: New\n"),
        format!(
            "## <g-emoji alias=\"tada\">🎉</g-emoji> New{}\n",
            anchor("tada-new")
        )
    );
}

#[test]
fn attributes_after_an_image_stay_with_the_image() {
    for source in [
        "![Map](map.svg){ width=300 }\n",
        "![Map](map.svg){ #map width=300 }\n",
        "# ![Map](map.svg){ width=300 }\n",
        "# ![Map](map.svg){ #map width=300 }\n",
        "## Berths ![Map](map.svg) {#map .wide}\n",
        "| a |\n| --- |\n| ![Map](map.svg){#map} |\n",
    ] {
        assert_eq!(standard(source), source, "{source}");
    }
}

#[test]
fn a_colon_and_a_space_define_a_term() {
    let list = standard(
        "Before.\n\nQuay\n: Where ==ships== lie.\n\n    - one\n\nTide\n\n:   \
         Water.\n\nAfter.\n",
    );
    for part in [
        "<dl>\n\n<dt>\n\nQuay\n\n</dt>\n\n<dd>\n\nWhere <mark>ships</mark> \
         lie.\n\n- one\n\n</dd>",
        "<dt>\n\nTide\n\n</dt>\n\n<dd>\n\nWater.\n\n</dd>",
    ] {
        assert!(list.contains(part), "{list}");
    }
    assert!(
        list.trim_end().ends_with("</dl>\n\nAfter."),
        "{list}"
    );
}

#[test]
fn details_are_a_group_when_they_are_whole() {
    let source = "<details open>\n<summary>More <b>and</b> \
                  `x`</summary>\n\nText **b**.\n\n</details>\n\nAfter.\n";
    let group = standard(source);
    assert!(
        group.contains("\"title\":\"More and x\""),
        "{group}"
    );
    assert!(group.contains("\"expanded\":true"), "{group}");
    assert!(group.contains("\"kind\":\"end\""), "{group}");
    assert!(!group.contains("details>"), "{group}");
    for source in [
        "<details>\n<summary>More</summary>\n\nText.\n",
        "<details>\n\nText.\n\n</details>\n",
        "Text.\n\n</details>\n",
    ] {
        assert_eq!(standard(source), source);
    }
}

#[test]
fn the_setting_decides_which_notations_count() {
    let source = "==a== ++b++ :smile: x^2^ https://a.example\n\n# T {#u}\n";
    let github = MarkdownNotation::Github.normalize(source).unwrap();
    assert!(
        github.contains("==a== ++b++ <g-emoji"),
        "{github}"
    );
    assert!(
        github.contains("x^2^ <https://a.example>"),
        "{github}"
    );
    assert!(github.contains("# T {#u}"), "{github}");
    assert!(standard(source).contains("++b++"));
    let all = MarkdownNotation::All.normalize(source).unwrap();
    assert!(
        all.contains("<mark>a</mark> <ins>b</ins>"),
        "{all}"
    );
}
