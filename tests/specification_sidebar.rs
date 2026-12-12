use grapharch::publication::{app::showcases, renderers::registry::Publisher};

#[tokio::test]
async fn specification_has_an_accessible_sidebar_resize_control()
-> anyhow::Result<()> {
    let (dataset, plans) = showcases::specification(std::path::Path::new(
        "examples/specification/project.ttl",
    ))
    .await?;
    let output = tempfile::tempdir()?;
    showcases::publish(
        &Publisher::new(dataset).with_edition(
            grapharch::publication::core::pdf_name::Edition::Default,
        ),
        &plans,
        output.path(),
    )
    .await?;
    let html = std::fs::read_to_string(
        output.path().join("specification/index.html"),
    )?;
    let document = scraper::Html::parse_document(&html);
    let selector = scraper::Selector::parse("[role=separator][aria-controls=toc][aria-orientation=vertical][tabindex='0']").unwrap();
    assert_eq!(
        document.select(&selector).count(),
        1,
        "provide one keyboard-accessible sidebar resize handle"
    );
    assert!(
        html.contains("pointerdown"),
        "drag behavior must ship with the generated page"
    );
    assert!(
        html.contains("ArrowRight"),
        "keyboard resizing must ship with the generated page"
    );
    let pdf_icon =
        scraper::Selector::parse("a.pdf-download[href$='.pdf'] svg text")
            .unwrap();
    assert!(
        document
            .select(&pdf_icon)
            .any(|node| node.text().collect::<String>() == "PDF"),
        "PDF download must have a recognizable PDF file icon"
    );
    Ok(())
}

#[tokio::test]
async fn specification_navigation_has_search_and_collapsible_sections()
-> anyhow::Result<()> {
    let (dataset, plans) = showcases::specification(std::path::Path::new(
        "examples/specification/project.ttl",
    ))
    .await?;
    let output = tempfile::tempdir()?;
    showcases::publish(
        &Publisher::new(dataset).with_edition(
            grapharch::publication::core::pdf_name::Edition::Default,
        ),
        &plans,
        output.path(),
    )
    .await?;
    let html = std::fs::read_to_string(
        output.path().join("specification/index.html"),
    )?;
    let document = scraper::Html::parse_document(&html);
    for selector in [
        "button[data-search-open]",
        "dialog#spec-search",
        "input#spec-search-query[type=search]",
        "select#spec-search-kind",
        "button[data-toc-collapse]",
        "button[data-toc-expand]",
    ] {
        assert_eq!(
            document
                .select(&scraper::Selector::parse(selector).unwrap())
                .count(),
            1,
            "missing {selector}"
        );
    }
    assert!(html.contains("aria-expanded"));
    assert!(html.contains("showModal"));
    Ok(())
}

#[tokio::test]
async fn sidebar_classification_accepts_fragments_with_multiple_subjects()
-> anyhow::Result<()> {
    let source = std::fs::read_to_string("examples/specification/project.ttl")?;
    let root = tempfile::tempdir()?;
    let path = root.path().join("project.ttl");
    std::fs::write(
        &path,
        source.replace(
            "ga:subject ex:subject",
            "ga:subject ex:subject, ex:another-subject",
        ),
    )?;
    let (dataset, plans) = showcases::specification(&path).await?;
    let output = tempfile::tempdir()?;
    showcases::publish(
        &Publisher::new(dataset).with_edition(
            grapharch::publication::core::pdf_name::Edition::Default,
        ),
        &plans,
        output.path(),
    )
    .await?;
    Ok(())
}
