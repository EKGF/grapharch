//! API operations remain documentable without their original sources.
use {
    anyhow::Result,
    grapharch::{
        app::quick_build::{BuildOptions, BuildRequest},
        registry::renderers::{PublishOutcome, Publisher},
    },
    grapharch_core::dataset::Dataset,
    tokio::fs,
};

#[tokio::test]
async fn openapi_operations_survive_export_and_source_removal() -> Result<()> {
    openapi_case("openapi.yaml").await
}
#[tokio::test]
async fn openapi_json_operations_survive_export_and_source_removal()
-> Result<()> {
    openapi_case("openapi.json").await
}
async fn openapi_case(filename: &str) -> Result<()> {
    let source = tempfile::tempdir()?;
    fs::write(source.path().join("README.md"), "# Pet service\n").await?;
    let yaml = r##"openapi: 3.1.0
info: {title: Pet service, version: '1', description: 'Public pet service contract'}
paths:
  /pets/{id}:
    parameters:
      - {name: id, in: path, required: true, schema: {type: integer}}
    get:
      operationId: getPet
      summary: Find a pet
      description: Returns the selected pet.
      security: [{bearerAuth: []}]
      responses:
        '200':
          description: A pet
          content:
            application/json:
              schema: {$ref: '#/components/schemas/Pet'}
components:
  securitySchemes:
    bearerAuth: {type: http, scheme: bearer}
  schemas:
    Pet: {type: object, properties: {name: {type: string}}}
"##;
    let content = if filename.ends_with(".json") {
        serde_json::to_string(&grapharch_yaml::from_str::<
            grapharch_yaml::Value,
        >(yaml)?)?
    } else {
        yaml.to_owned()
    };
    fs::write(source.path().join(filename), content).await?;
    let output = tempfile::tempdir()?;
    let (dataset, plan) = BuildRequest {
        source:  source.path().into(),
        output:  Some(output.path().join("build")),
        options: BuildOptions::offline(),
    }
    .collect()
    .await?;
    let archive = output.path().join("archive.nq");
    dataset.export(archive.clone()).await?;
    source.close()?;
    let restored = Dataset::memory()?;
    restored.import(archive).await?;
    let PublishOutcome::Published(site) = Publisher::new(restored)
        .render(&plan, output.path())
        .await?
    else {
        panic!("expected site")
    };
    let api =
        fs::read_to_string(site.directory.join("code/api/index.html")).await?;
    assert!(api.contains("GET /pets/{id}"));
    let operation = fs::read_to_string(site.directory.join(format!(
        "code/api/{filename}/openapi/get/~2fpets~2f~7bid~7d/index.html"
    )))
    .await?;
    assert!(operation.contains("bearerAuth"));
    assert!(operation.contains("Returns the selected pet."));
    assert!(operation.contains("integer"));
    let graph = fs::read_to_string(output.path().join("archive.nq")).await?;
    assert!(graph.contains("ApiOperation"));
    assert!(
        graph.contains("#ApiSection>"),
        "API pages use the chapter section vocabulary"
    );
    assert!(
        !graph.contains("#sourceLine> \"0\""),
        "unknown source lines must be absent, not invented as zero"
    );
    assert!(graph.contains("Public pet service contract"));
    assert!(graph.contains("bearerAuth"));
    assert!(graph.contains("#/components/schemas/Pet"));
    Ok(())
}

#[tokio::test]
async fn framework_routes_are_collected_without_executing_code() -> Result<()> {
    for (file, body, path, framework) in [
        (
            "app.py",
            "from fastapi import FastAPI, APIRouter\nfrom pydantic import \
             BaseModel\napp = FastAPI()\nrouter = \
             APIRouter(prefix='/pets')\nclass Pet(BaseModel):\n    name: \
             str\n@router.get('/{id}', response_model=Pet)\nasync def \
             get_pet(id: int) -> Pet:\n    return \
             Pet(name='x')\napp.include_router(router, prefix='/v1')\nraise \
             RuntimeError('must never execute')\n",
            "/v1/pets/{id}",
            "FastAPI",
        ),
        (
            "api.rs",
            "use axum::{Router, routing::get};\nfn app() -> Router { \
             Router::new().nest(\"/v1\", Router::new().route(\"/pets/{id}\", \
             get(get_pet))) }\nasync fn get_pet() -> String { \
             unimplemented!() }\n",
            "/v1/pets/{id}",
            "Axum",
        ),
    ] {
        let source = tempfile::tempdir()?;
        fs::write(source.path().join("README.md"), "# Service\n").await?;
        fs::write(source.path().join(file), body).await?;
        if file == "app.py" {
            fs::write(
                source.path().join("pyproject.toml"),
                "[project]\nname='pet-service'\nversion='0.1.0'\n",
            )
            .await?;
        }
        let output = tempfile::tempdir()?;
        let (dataset, plan) = BuildRequest {
            source:  source.path().into(),
            output:  Some(output.path().join("build")),
            options: BuildOptions::offline(),
        }
        .collect()
        .await?;
        let graph = output.path().join("archive.nq");
        dataset.export(graph.clone()).await?;
        source.close()?;
        let restored = Dataset::memory()?;
        restored.import(graph).await?;
        let PublishOutcome::Published(site) = Publisher::new(restored)
            .render(&plan, output.path())
            .await?
        else {
            panic!("site expected")
        };
        let api =
            fs::read_to_string(site.directory.join("code/api/index.html"))
                .await?;
        assert!(
            api.contains(path),
            "missing composed route for {framework}"
        );
        assert!(api.contains(framework));
        if file == "app.py" {
            let operation = fs::read_to_string(site.directory.join(
                "code/api/app.py/app/get/~2fv1~2fpets~2f~7bid~7d/index.html",
            ))
            .await?;
            assert!(
                operation.contains(
                    "code/python/modules/app/async~20function/get_pet/"
                ),
                "observed handler must link to its Code page"
            );
        }
    }
    Ok(())
}

#[tokio::test]
async fn fastapi_imported_routers_preserve_mount_prefixes() -> Result<()> {
    let source = tempfile::tempdir()?;
    fs::create_dir_all(source.path().join("service/routers")).await?;
    fs::write(source.path().join("README.md"), "# Service\n").await?;
    fs::write(
        source.path().join("service/app.py"),
        "from fastapi import FastAPI\nfrom .routers.pets import router as \
         pets\napp = FastAPI()\napp.include_router(pets, prefix='/v1')\n",
    )
    .await?;
    fs::write(
        source.path().join("service/routers/pets.py"),
        "from fastapi import APIRouter\nrouter = \
         APIRouter(prefix='/pets')\n@router.get('/{id}')\ndef find(id: int): \
         pass\n",
    )
    .await?;
    let output = tempfile::tempdir()?;
    let (dataset, plan) = BuildRequest {
        source:  source.path().into(),
        output:  Some(output.path().join("build")),
        options: BuildOptions::offline(),
    }
    .collect()
    .await?;
    let archive = output.path().join("archive.nq");
    dataset.export(archive.clone()).await?;
    source.close()?;
    let restored = Dataset::memory()?;
    restored.import(archive).await?;
    let PublishOutcome::Published(site) = Publisher::new(restored)
        .render(&plan, output.path())
        .await?
    else {
        panic!("site expected")
    };
    let api =
        fs::read_to_string(site.directory.join("code/api/index.html")).await?;
    assert!(api.contains("GET /v1/pets/{id}"));
    Ok(())
}

#[tokio::test]
async fn unresolved_api_declarations_reach_the_quality_report() -> Result<()> {
    let source = tempfile::tempdir()?;
    fs::write(source.path().join("README.md"), "# Service\n").await?;
    fs::write(
        source.path().join("app.py"),
        "from fastapi import FastAPI\napp = FastAPI()\n@app.get(PATH)\ndef \
         find(): pass\n",
    )
    .await?;
    let output = tempfile::tempdir()?;
    let (dataset, plan) = BuildRequest {
        source:  source.path().into(),
        output:  Some(output.path().join("build")),
        options: BuildOptions::offline(),
    }
    .collect()
    .await?;
    let archive = output.path().join("archive.nq");
    dataset.export(archive.clone()).await?;
    source.close()?;
    let graph = fs::read_to_string(&archive).await?;
    assert!(graph.contains("api-static-resolution"));
    let restored = Dataset::memory()?;
    restored.import(archive).await?;
    let PublishOutcome::Published(site) = Publisher::new(restored)
        .render(&plan, output.path())
        .await?
    else {
        panic!("site expected")
    };
    let report =
        fs::read_to_string(site.directory.join("quality-issues.html")).await?;
    assert!(report.contains("Unresolved dynamic path"));
    // The reference itself says that it is not complete.
    let api = fs::read_to_string(
        site.directory.join("code/api/app.py/app/index.html"),
    )
    .await?;
    assert!(
        api.contains("This API reference is incomplete."),
        "{api}"
    );
    Ok(())
}
