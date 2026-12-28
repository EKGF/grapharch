//! A page as the reader sees it: `grapharch.js` puts the large parts that
//! pages have in common, such as the menu, in their place.
use {
    serde::Deserialize,
    std::{collections::BTreeMap, path::Path},
};

const START: &str = "<div class=\"page-part\">";
const FILL: &str = "</div><script>graphArch.fill(";
const END: &str = ")</script>";
const HREF: &str = " href=\"";

/// What the page has beyond the shared part, by position.
#[derive(Deserialize)]
struct State {
    #[serde(default)]
    current: BTreeMap<usize, String>,
    #[serde(default)]
    open:    Vec<usize>,
}

/// `html`, a page of the website in `site`, with its shared parts.
pub fn whole(html: &str, site: &Path) -> String {
    let mut page = html.to_owned();
    while let Some(start) = page.find(START) {
        let fill = start + page[start..].find(FILL).expect("a filled part");
        let arguments = fill + FILL.len();
        let end = arguments + page[arguments..].find(END).unwrap();
        let (name, prefix, state): (String, String, State) =
            serde_json::from_str(&format!("[{}]", &page[arguments..end]))
                .unwrap();
        assert!(
            page[..start].contains(&format!(
                "<script src=\"{prefix}grapharch-parts/{name}.js\"></script>"
            )),
            "the page loads the part"
        );
        let part = part(&name, &prefix, &state, site);
        page.replace_range(start..end + END.len(), &part);
    }
    page
}

fn part(name: &str, prefix: &str, state: &State, site: &Path) -> String {
    let file = site.join(format!("grapharch-parts/{name}.js"));
    let text = std::fs::read_to_string(&file)
        .unwrap_or_else(|error| panic!("{}: {error}", file.display()));
    let html: String = serde_json::from_str(
        text.strip_prefix(&format!("graphArch.part(\"{name}\","))
            .and_then(|rest| rest.strip_suffix(");\n"))
            .expect("the file hands the part over"),
    )
    .unwrap();
    let mut page = String::new();
    let (mut links, mut branches) = (0, 0);
    for piece in html.split_inclusive('>') {
        let (text, tag) =
            piece.split_at(piece.find('<').unwrap_or(piece.len()));
        page.push_str(text);
        let mut tag = tag.replacen(
            &format!("{HREF}~/"),
            &format!("{HREF}{prefix}"),
            1,
        );
        if tag.starts_with("<a ") {
            if let Some(value) = state.current.get(&links) {
                tag.insert_str(2, &format!(" aria-current=\"{value}\""));
            }
            links += 1;
        } else if tag.starts_with("<details") {
            if state.open.contains(&branches) {
                tag = format!("{} open>", tag.trim_end_matches('>'));
            }
            branches += 1;
        }
        page.push_str(&tag);
    }
    page
}
