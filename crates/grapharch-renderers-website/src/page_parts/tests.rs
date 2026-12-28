use {
    super::{MAX_WHOLE, PageParts, ShortMenu, owns, shared_html::SharedHtml},
    crate::sidebar_tree::{Current, GroupPlace, SidebarLink, group},
};

/// The menu of a harbour with `quays` quays of three berths, on the page at
/// `current`.
fn menu(quays: usize, current: &str, prefix: &str) -> String {
    let link = |route: &str| {
        SidebarLink {
            id: &format!("urn:harbour:{route}"),
            route,
            label: &format!("Berth & quay {route}"),
            current: if route == current {
                Current::Page
            } else if current.starts_with(route) && !route.is_empty() {
                Current::Within
            } else {
                Current::Not
            },
            hint: Some("a > b"),
            note: None,
        }
        .leaf(prefix)
    };
    let mut quay_items = String::new();
    for quay in 0..quays {
        let berths: String = (0..3)
            .map(|berth| link(&format!("quay-{quay}/berth-{berth}/")))
            .collect();
        let route = format!("quay-{quay}/");
        quay_items.push_str(
            &SidebarLink {
                id:      &route,
                route:   &route,
                label:   &route,
                current: (route == current).into(),
                hint:    None,
                note:    None,
            }
            .branch(prefix, current.starts_with(&route), &berths),
        );
    }
    let office = format!(
        "{}<li><a href=\"https://port.example.org/a:b\">Port</a></li><li><a \
         href=\"#top\">Top</a></li>",
        link("office/")
    );
    group(
        "urn:quays",
        GroupPlace::First,
        "Quays",
        "Quays",
        &quay_items,
    ) + &group(
        "urn:office",
        GroupPlace::Later,
        "Office",
        "Office",
        &office,
    )
}

#[test]
fn the_pages_of_a_website_share_one_menu_that_becomes_their_own() {
    let mut shared = Vec::new();
    for (current, prefix) in [
        ("quay-1/", "../"),
        ("quay-1/berth-2/", "../../"),
        ("office/", "../"),
        ("report", "./"),
        ("elsewhere/", ""),
    ] {
        let own = menu(30, current, prefix);
        let found = SharedHtml::of(&own, prefix).unwrap();
        assert_eq!(found.restore(prefix), own, "{current}");
        shared.push(found.html);
    }
    shared.dedup();
    assert_eq!(shared.len(), 1);
}

#[test]
fn a_link_to_the_home_page_leads_there_from_every_page() {
    for (address, prefix, restored) in
        [("../", "../", "../"), ("", "", "./"), ("./", "", "./")]
    {
        let html = |address: &str| format!("<a href=\"{address}\">Home</a>");
        let shared = SharedHtml::of(&html(address), prefix).unwrap();
        assert_eq!(shared.html, html("~/"));
        assert_eq!(shared.restore(prefix), html(restored));
    }
}

#[test]
fn a_part_with_an_address_of_another_kind_is_not_shared() {
    for html in [
        "<a href=\"berth/\">Berth</a>",
        "<img src=\"../quay.png\">",
        "<a title=\">\" href=\"../berth/\">Berth</a>",
    ] {
        assert!(SharedHtml::of(html, "../").is_none(), "{html}");
    }
}

#[test]
fn a_page_has_a_small_menu_itself() {
    let parts = PageParts::default();
    let mut page = parts.of_page("../");
    let small = menu(1, "quay-0/", "../");
    assert!(small.len() <= MAX_WHOLE);
    let placed = page.place(&small, |_| unreachable!("the menu is small"));
    assert_eq!(placed.html(), small);
    assert_eq!(page.head(), "");
}

#[test]
fn a_page_has_the_way_to_itself_and_loads_a_large_menu() {
    let parts = PageParts::default();
    let mut page = parts.of_page("../../");
    let own = menu(30, "quay-7/berth-1/", "../../");
    let html = page
        .place(&own, |prefix| ShortMenu::of(&own, prefix).html())
        .html();
    assert!(html.len() < own.len() / 10, "{html}");
    let links = |html: &str| -> Vec<String> {
        scraper::Html::parse_fragment(html)
            .select(&scraper::Selector::parse("a").unwrap())
            .map(|link| link.attr("href").unwrap().to_owned())
            .collect()
    };
    assert_eq!(links(&html), [
        "../../quay-7/",
        "../../quay-7/berth-1/"
    ]);
    let head = page.head();
    let name = head
        .strip_prefix("<script src=\"../../grapharch-parts/")
        .and_then(|rest| rest.strip_suffix(".js\"></script>"))
        .unwrap();
    assert!(html.contains(&format!(
        "graphArch.fill(\"{name}\",\"../../\",{{"
    )));
    // A page that the menu does not have still leads to the website.
    let own = menu(30, "report", "./");
    let mut page = parts.of_page("./");
    let html = page
        .place(&own, |prefix| ShortMenu::of(&own, prefix).html())
        .html();
    assert_eq!(links(&html), ["./"]);
    assert_eq!(page.head(), head.replace("../../", "./"));
}

#[tokio::test]
async fn each_part_is_written_once() -> anyhow::Result<()> {
    let stage = async_fs_io::TempDir::create(std::env::temp_dir()).await?;
    let parts = PageParts::default();
    let mut files = Vec::new();
    for quay in ["quay-1/", "quay-2/"] {
        let own = menu(30, quay, "../");
        let _ = parts.of_page("../").place(&own, |_| String::new());
        parts.write(stage.path(), &mut files).await?;
    }
    assert_eq!(files.len(), 1);
    assert!(owns(&files[0]));
    let text =
        async_fs_io::read_string_bounded(stage.path().join(&files[0]), 1 << 20)
            .await?;
    let html = text
        .strip_prefix("graphArch.part(\"")
        .and_then(|rest| rest.split_once("\",")?.1.strip_suffix(");\n"))
        .unwrap();
    let html: String = serde_json::from_str(html)?;
    assert!(html.contains("href=\"~/quay-1/berth-0/\""));
    assert!(!html.contains("aria-current"));
    Ok(())
}
