use super::*;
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
    assert!(openapi::parse("openapi: 3.1.0\ninfo: {title: Test}\npaths: {/x: {$ref: 'https://example.org/x'}}").is_err());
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
    assert!(apis[0].diagnostics[0].contains("dynamic path"));
    let apis = axum::parse(
        "use axum::{Router, routing::get};\nfn app() -> Router { \
         Router::new().route(PATH, get(x)) }",
    )?;
    assert!(apis[0].operations.is_empty());
    assert!(apis[0].diagnostics[0].contains("route path"));
    Ok(())
}

#[test]
fn axum_expansion_fails_at_the_operation_budget() {
    let mut source = String::from(
        "use axum::{Router, routing::get};\nfn app() -> Router { let r = \
         Router::new().route(\"/x\", get(x));\n",
    );
    for _ in 0..13 {
        source.push_str("let r = r.merge(r);\n");
    }
    source.push_str("r }\n");
    let error = match axum::parse(&source) {
        Ok(_) => panic!("expected a budget error"),
        Err(error) => error,
    };
    assert!(error.to_string().contains("budget"), "{error}");
}

#[test]
fn fastapi_metadata_budget_applies_across_all_routers_in_a_source() {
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
    let error = match fastapi::parse(&source) {
        Ok(_) => panic!("expected a source metadata budget error"),
        Err(error) => error,
    };
    assert!(error.to_string().contains("budget"), "{error}");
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
