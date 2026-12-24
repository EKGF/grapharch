use super::{model::Api, *};

/// What the reference of `api` says it does not list.
fn omissions(api: &Api) -> Vec<String> {
    api.findings
        .clone()
        .into_all()
        .iter()
        .filter(|finding| finding.omits())
        .map(|finding| finding.text().to_owned())
        .collect()
}

#[test]
fn openapi_inheritance_and_local_parameter_references() -> Result<()> {
    let apis = openapi::parse(
        r##"openapi: 3.1.0
info: {title: Test, version: '1'}
security: [{bearer: []}]
paths:
  /pets:
    parameters: [{$ref: '#/components/parameters/Limit'}]
    get:
      responses: {'200': {description: OK}}
components:
  parameters:
    Limit: {name: limit, in: query, schema: {type: integer}}
"##,
    )?;
    assert!(apis[0].operations[0].detail.contains("limit"));
    assert!(apis[0].operations[0].detail.contains("bearer"));
    let apis = openapi::parse(
        "openapi: 3.1.0\ninfo: {title: Test}\npaths:\n  /x: {$ref: \
         'https://example.org/x'}\n  /y: {get: {summary: Kept}}\n",
    )?;
    assert_eq!(apis[0].operations.len(), 1);
    assert_eq!(apis[0].operations[0].path, "/y");
    assert!(omissions(&apis[0])[0].contains("https://example.org/x"));
    Ok(())
}
#[test]
fn framework_names_are_not_matched_by_decorator_spelling_alone() -> Result<()> {
    assert!(
        fastapi::parse(
            "from other import FastAPI\napp = FastAPI()\n@app.get('/x')\ndef \
             x(): pass\n"
        )?
        .is_empty()
    );
    assert!(
        axum::parse(
            "use other::Router;\nfn app() { Router::new().route(\"/x\", \
             get(x)); }"
        )?
        .is_empty()
    );
    Ok(())
}
#[test]
fn dynamic_paths_are_diagnostics_not_guessed_operations() -> Result<()> {
    let apis = fastapi::parse(
        "from fastapi import FastAPI\napp=FastAPI()\n@app.get(PREFIX + \
         '/x')\ndef x(): pass\n",
    )?;
    assert!(apis[0].operations.is_empty());
    assert!(omissions(&apis[0])[0].contains("dynamic path"));
    let apis = axum::parse(
        "use axum::{Router, routing::get};\nfn app() -> Router { \
         Router::new().route(PATH, get(x)) }",
    )?;
    assert!(apis[0].operations.is_empty());
    assert!(omissions(&apis[0])[0].contains("route path"));
    Ok(())
}

#[test]
fn a_long_axum_router_is_read_completely() -> Result<()> {
    // One call per route: 300 calls on one router, far more than nest.
    let mut source = String::from(
        "use axum::{Router, routing::get};\nfn harbour() -> Router {\n    \
         Router::new()\n",
    );
    for berth in 0..300 {
        source.push_str(&format!(
            "        .route(\"/berth/{berth}\", get(show).put(moor))\n"
        ));
    }
    source.push_str("        .merge(tides::routes())\n");
    source.push_str("        .layer(Log::new())\n}\n");
    let apis = axum::parse(&source)?;
    assert_eq!(apis[0].operations.len(), 600);
    // An unresolved call is quoted without the routes before it.
    assert_eq!(omissions(&apis[0]), ["Unresolved Axum merged \
                                      router: .merge(tides :: \
                                      routes ())"]);
    assert_eq!(apis[0].findings.clone().into_all().len(), 2);
    Ok(())
}

#[test]
fn middleware_on_a_path_does_not_cost_its_methods() -> Result<()> {
    let apis = axum::parse(
        "use axum::{Router, routing::get};\nfn app() -> Router { \
         Router::new().route(\"/x\", get(x).layer(auth()).post(y)) }",
    )?;
    let methods: Vec<_> = apis[0]
        .operations
        .iter()
        .map(|operation| operation.method.as_str())
        .collect();
    assert_eq!(methods, ["GET", "POST"]);
    assert!(omissions(&apis[0]).is_empty());
    Ok(())
}

#[test]
fn axum_expansion_beyond_the_operation_budget_is_partial() -> Result<()> {
    let mut source = String::from(
        "use axum::{Router, routing::get};\nfn app() -> Router { let r = \
         Router::new().route(\"/x\", get(x));\n",
    );
    for level in 0..13 {
        source.push_str(&format!("let r = r.nest(\"/{level}\", r);\n"));
    }
    source.push_str("r }\n");
    let apis = axum::parse(&source)?;
    assert_eq!(apis[0].operations.len(), model::MAX_OPERATIONS);
    assert!(
        omissions(&apis[0])[0].contains("more than 4096 operations"),
        "{:?}",
        omissions(&apis[0])
    );
    Ok(())
}

#[test]
fn axum_routers_nested_too_deep_are_partial() -> Result<()> {
    let mut router = "Router::new().route(\"/deep\", get(x))".to_owned();
    for _ in 0..70 {
        router = format!(
            "Router::new().route(\"/level\", get(x)).nest(\"/in\", {router})"
        );
    }
    let apis = axum::parse(&format!(
        "use axum::{{Router, routing::get}};\nfn app() -> Router {{ {router} \
         }}"
    ))?;
    assert_eq!(apis[0].operations.len(), 65);
    assert!(omissions(&apis[0])[0].contains("more than 64 deep"));
    Ok(())
}

#[test]
fn an_operation_that_cannot_be_listed_costs_only_itself() -> Result<()> {
    let apis = axum::parse(
        "use axum::{Router, routing::get};\nfn app() -> Router { \
         Router::new().route(\"/x\", get(a)).route(\"/x\", \
         get(b)).route(\"y\", get(c)).route(\"/z\", get(d)) }",
    )?;
    let paths: Vec<_> = apis[0]
        .operations
        .iter()
        .map(|op| op.path.as_str())
        .collect();
    assert_eq!(paths, ["/x", "/z"]);
    assert_eq!(omissions(&apis[0]).len(), 2);
    Ok(())
}

#[test]
fn an_empty_fastapi_path_takes_the_prefix_of_its_router() -> Result<()> {
    let apis = fastapi::parse(
        "from fastapi import FastAPI, APIRouter\napp = FastAPI()\nr = \
         APIRouter(prefix='/ships')\n@r.get('')\ndef ships(): \
         pass\napp.include_router(r)\n",
    )?;
    assert_eq!(apis[0].operations[0].path, "/ships");
    assert!(omissions(&apis[0]).is_empty());
    Ok(())
}

#[test]
fn an_ambiguous_fastapi_router_costs_only_itself() -> Result<()> {
    let apis = fastapi::parse(
        "from fastapi import FastAPI\napp = FastAPI()\nold = FastAPI()\nold = \
         make()\n@app.get('/x')\ndef x(): pass\n@old.get('/y')\ndef y(): \
         pass\n",
    )?;
    assert_eq!(apis.len(), 1);
    assert_eq!(apis[0].operations[0].path, "/x");
    assert!(omissions(&apis[0])[0].contains("ambiguous"));
    Ok(())
}

#[test]
fn a_fastapi_router_that_includes_itself_is_partial() -> Result<()> {
    let apis = fastapi::parse(
        "from fastapi import FastAPI, APIRouter\napp = FastAPI()\na = \
         APIRouter()\nb = APIRouter()\n@a.get('/x')\ndef x(): \
         pass\napp.include_router(a)\na.include_router(b)\nb.include_router(a, \
         prefix='/again')\n",
    )?;
    assert_eq!(apis[0].operations.len(), 1);
    assert!(omissions(&apis[0])[0].contains("includes itself"));
    Ok(())
}

#[test]
fn fastapi_metadata_beyond_the_budget_of_a_source_is_partial() -> Result<()> {
    let mut source = String::from(
        "from fastapi import APIRouter\nclass Model:\n    text = '",
    );
    source.push_str(&"x".repeat(512 * 1024));
    source.push_str("'\n");
    for i in 0..70 {
        source.push_str(&format!(
            "r{i} = APIRouter()\n@r{i}.get('/x')\ndef f{i}(): pass\n"
        ));
    }
    let apis = fastapi::parse(&source)?;
    assert_eq!(apis.len(), 70);
    let complete = apis
        .iter()
        .filter(|api| api.operations.len() == 1 && omissions(api).is_empty())
        .count();
    assert!((60..70).contains(&complete), "{complete}");
    assert!(
        apis.iter()
            .filter(|api| api.operations.is_empty())
            .all(|api| omissions(api)[0].contains("32 MiB"))
    );
    Ok(())
}

#[tokio::test]
async fn only_a_file_that_names_a_framework_is_an_api_source() -> Result<()> {
    let directory = tempfile::tempdir()?;
    let large = "// tide\n".repeat(160 * 1024);
    for (name, body, outcome) in [
        ("latin.rs", b"// caf\xe9\n".to_vec(), "none"),
        ("broken.py", b"def (:\n".to_vec(), "none"),
        ("large.rs", large.clone().into_bytes(), "none"),
        (
            "large_api.rs",
            format!("{large}use axum::Router;\n").into_bytes(),
            "more than the 1 MiB",
        ),
        (
            "small.rs",
            b"use axum::Router;\n".to_vec(),
            "source",
        ),
    ] {
        let path = directory.path().join(name);
        std::fs::write(&path, body)?;
        let read = match ApiSource::read(&path, name).await {
            Ok((_, None)) => "none".to_owned(),
            Ok((_, Some(_))) => "source".to_owned(),
            Err(error) => format!("{error:#}"),
        };
        assert!(read.contains(outcome), "{name}: {read}");
    }
    Ok(())
}

#[test]
fn mounted_fastapi_router_dependency_declarations_are_retained() -> Result<()> {
    let apis = fastapi::parse(
        r#"from fastapi import FastAPI, APIRouter
app = FastAPI()
router = APIRouter(dependencies=[Depends(require_auth)])
@router.get('/x')
def x(): pass
app.include_router(router)
"#,
    )?;
    assert!(apis[0].detail.contains("Depends(require_auth)"));
    Ok(())
}

#[test]
fn api_source_kind_respects_json_schema_precedence() {
    assert!(!supported(std::path::Path::new(
        "openapi.schema.json"
    )));
    assert!(supported(std::path::Path::new(
        ".temporary/api/OpenAPI.JSON"
    )));
}

#[test]
fn openapi_root_metadata_extensions_are_retained() -> Result<()> {
    let apis = openapi::parse(
        r#"{"openapi":"3.1.0","info":{"title":"Test","version":"1"},"paths":{},"tags":[{"name":"pets","description":"Pet operations"}],"x-harbour":"retained extension sentinel"}"#,
    )?;
    assert!(apis[0].detail.contains("retained extension sentinel"));
    assert!(apis[0].detail.contains("Pet operations"));
    Ok(())
}

#[test]
fn type_only_python_globals_are_not_api_constructors() -> Result<()> {
    assert!(fastapi::parse("value: int\n")?.is_empty());
    let apis = fastapi::parse(
        r#"from fastapi import FastAPI
app: FastAPI
app = FastAPI()
@app.get('/x')
def find(): pass
"#,
    )?;
    assert_eq!(apis[0].operations[0].path, "/x");
    Ok(())
}

#[test]
fn shadowed_or_rebound_fastapi_symbols_are_not_guessed() {
    for source in [
        r#"from fastapi import FastAPI
FastAPI = OtherFactory
app = FastAPI()
@app.get('/not-http')
def find(): pass
"#,
        r#"from fastapi import FastAPI
app = FastAPI()
app = OtherFactory()
@app.get('/not-http')
def find(): pass
"#,
        r#"from fastapi import FastAPI
def FastAPI(): pass
app = FastAPI()
@app.get('/not-http')
def find(): pass
"#,
    ] {
        let error = match fastapi::parse(source) {
            Ok(_) => {
                panic!("ambiguous binding must not create HTTP operations")
            },
            Err(error) => error,
        };
        assert!(error.to_string().contains("ambiguous"), "{error}");
    }
}
