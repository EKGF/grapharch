//! Give a card's primary destination one native, full-card link.
use {
    html5ever::{QualName, local_name, ns},
    scraper::{ElementRef, Html, Node, Selector},
};

pub(super) fn authored(body: String) -> String {
    if !body.contains("ga-card-group") {
        return body;
    }
    render(body, ".ga-card-group > ul > li")
}

pub(super) fn project(body: String) -> String {
    if !body.contains("project-card") {
        return body;
    }
    render(body, ".project-card")
}

fn render(body: String, selector: &str) -> String {
    let cards = Selector::parse(selector).unwrap();
    let anchors = Selector::parse("a[href]").unwrap();
    let mut document = Html::parse_fragment(&body);
    // Bounded by the existing per-page Markdown budget.
    let cards: Vec<_> = document.select(&cards).map(|card| card.id()).collect();
    let mut changed = false;
    for id in cards {
        let card = ElementRef::wrap(document.tree.get(id).unwrap()).unwrap();
        let content = card
            .child_elements()
            .find(|element| {
                element
                    .value()
                    .classes()
                    .any(|class| class == "project-card-content")
            })
            .unwrap_or(card);
        let Some(title) = card_title(content) else {
            continue
        };
        if !matches!(
            title.value().name(),
            "a" | "strong" | "h2" | "h3" | "h4"
        ) {
            continue;
        }
        let title_text = title.text().collect::<String>();
        if title_text.trim().is_empty() {
            continue;
        }
        let primary = if destination(title).is_some() {
            Some(title)
        } else {
            let mut links = title.select(&anchors);
            match (links.next(), links.next()) {
                (Some(link), None)
                    if destination(link).is_some() &&
                        link.text().collect::<String>().trim() ==
                            title_text.trim() =>
                {
                    Some(link)
                },
                (None, _) => None,
                _ => continue,
            }
        };
        // A standalone action, or an icon-marked Learn more link at the
        // end of its paragraph, can declare the card's destination.
        let actions: Vec<_> = content
            .child_elements()
            .filter(|row| row.value().name() == "p")
            .filter_map(|row| {
                let link = row.child_elements().last()?;
                if link.value().name() != "a" || destination(link).is_none() {
                    return None;
                }
                let standalone = single_element(row)
                    .is_some_and(|only| only.id() == link.id());
                let learn_more = link
                    .text()
                    .collect::<String>()
                    .trim()
                    .eq_ignore_ascii_case("Learn more");
                let trailing_icon = learn_more &&
                    link.child_elements().any(|icon| {
                        icon.value().name() == "svg" &&
                            icon.value()
                                .classes()
                                .any(|class| class == "inline-icon")
                    }) &&
                    link.next_siblings().all(|node| {
                        node.value()
                            .as_text()
                            .is_some_and(|text| text.trim().is_empty())
                    });
                (standalone || trailing_icon).then_some((
                    link,
                    if standalone { row.id() } else { link.id() },
                    learn_more,
                ))
            })
            .collect();
        let sole = match actions.as_slice() {
            [(link, _, learn_more)] => Some((*link, *learn_more)),
            _ => None,
        };
        let Some(link) = primary.or(sole.map(|(link, _)| link)) else {
            continue;
        };
        let Some(href) = destination(link) else {
            continue;
        };
        let promoted =
            primary.is_none() && sole.is_some_and(|(_, learn_more)| learn_more);
        let duplicates: Vec<_> = actions
            .into_iter()
            .filter(|(action, _, learn_more)| {
                *learn_more &&
                    primary.is_none_or(|link| action.id() != link.id()) &&
                    destination(*action) == Some(href)
            })
            .map(|(_, id, _)| id)
            .collect();
        let title_id = title.id();
        let anchor_id = link.id();
        let mut element = link.value().clone();
        if let Some((_, classes)) = element
            .attrs
            .iter_mut()
            .find(|(name, _)| name.local == local_name!("class"))
        {
            *classes = format!("{classes} ga-card-primary").into();
        } else {
            element.attrs.push((
                QualName::new(None, ns!(), local_name!("class")),
                "ga-card-primary".into(),
            ));
        }
        if promoted {
            let content: Vec<_> =
                title.children().map(|child| child.id()).collect();
            let id = document
                .tree
                .get_mut(title_id)
                .unwrap()
                .append(Node::Element(element))
                .id();
            for child in content {
                document.tree.get_mut(id).unwrap().append_id(child);
            }
        } else {
            *document.tree.get_mut(anchor_id).unwrap().value() =
                Node::Element(element);
        }
        for row in duplicates {
            document.tree.get_mut(row).unwrap().detach();
        }
        changed = true;
    }
    if changed {
        document.root_element().inner_html()
    } else {
        body
    }
}

fn card_title(content: ElementRef<'_>) -> Option<ElementRef<'_>> {
    let first = content.child_elements().find(|child| {
        !child.value().classes().any(|class| {
            matches!(class, "identifier-badge" | "project-card-icon")
        })
    })?;
    if first
        .value()
        .classes()
        .any(|class| class == "project-card-title")
    {
        first.child_elements().next()
    } else if first.value().name() == "p" {
        if let Some(title) = single_element(first) {
            return Some(title);
        }
        // Material permits a decorative icon before a bold card title and
        // a plain-text subtitle after it.
        first
            .children()
            .find_map(|node| {
                if node
                    .value()
                    .as_text()
                    .is_some_and(|text| text.trim().is_empty()) ||
                    ElementRef::wrap(node).is_some_and(|element| {
                        element.value().attr("aria-hidden") == Some("true") ||
                            element
                                .value()
                                .classes()
                                .any(|class| class == "identifier-badge")
                    })
                {
                    return None;
                }
                Some(
                    ElementRef::wrap(node)
                        .filter(|element| element.value().name() == "strong"),
                )
            })
            .flatten()
    } else {
        Some(first)
    }
}

fn destination(link: ElementRef<'_>) -> Option<&str> {
    link.value()
        .attr("href")
        .filter(|href| !href.trim().is_empty() && *href != "#")
}

fn single_element(element: ElementRef<'_>) -> Option<ElementRef<'_>> {
    let mut selected = None;
    for node in element.children() {
        if let Some(child) = ElementRef::wrap(node) {
            if child
                .value()
                .classes()
                .any(|class| class == "identifier-badge")
            {
                continue;
            }
            if selected.replace(child).is_some() {
                return None;
            }
        } else if node
            .value()
            .as_text()
            .is_some_and(|text| !text.trim().is_empty())
        {
            return None;
        }
    }
    selected
}
