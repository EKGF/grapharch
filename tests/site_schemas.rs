//! Schema files of every supported language are read without running them
//! and listed under Data, Schemas, with their language, modelling level and
//! entities.
#[path = "support/site_fixture.rs"]
mod site_fixture;

use {
    anyhow::Result,
    site_fixture::{build, current_tab, overview, page, sidebar, table, texts},
};

#[tokio::test]
async fn every_schema_language_is_listed_with_its_level_and_entities()
-> Result<()> {
    let built = build("schemas").await?;
    let site = built.site();
    let rows = overview(&page(&site, "data"));
    let schemas = rows
        .iter()
        .find(|row| row.0 == "Schemas")
        .expect("Schemas row");
    assert_eq!(schemas.1, "10", "{rows:?}");
    let index = page(&site, "data/schemas");
    assert_eq!(current_tab(&index), ["Data"]);
    let listed: Vec<_> = table(&index)
        .into_iter()
        .map(|(cells, _)| cells[..4].join(" | "))
        .collect();
    assert_eq!(listed, [
        "api/openapi.yaml | OpenAPI components | Unknown | 1",
        "avro/berth.avsc | Avro schema | Unknown | 1",
        "db/schema.sql | SQL DDL | Physical | 1",
        "graphql/schema.graphql | GraphQL SDL | Unknown | 1",
        "harbour/models.py | Python ORM models | Physical | 1",
        "models/berths.yml | dbt models | Physical | 1",
        "prisma/schema.prisma | Prisma schema | Physical | 1",
        "proto/berth.proto | Protocol Buffers | Unknown | 1",
        "schemas/berth.schema.json | JSON Schema | Unknown | 1",
        "xsd/berth.xsd | XML Schema | Unknown | 1",
    ]);
    let navigation = sidebar(&index);
    assert!(
        navigation.contains("db/schema.sql"),
        "{navigation}"
    );
    let sql = page(&site, "data/schemas/db/schema.sql");
    assert_eq!(texts(&sql, "main h2"), ["berth"]);
    assert_eq!(texts(&sql, "main h2 + ul li"), ["id", "length"]);
    // The Python models file is a schema, not collected code.
    assert!(
        !site.join("code").exists(),
        "models.py was documented as code"
    );
    Ok(())
}
