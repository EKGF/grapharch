use {
    super::{SchemaLanguage, extract},
    std::path::Path,
};

fn names(schema: &super::model::Schema) -> Vec<String> {
    schema
        .entities
        .iter()
        .map(|entity| format!("{}({})", entity.name, entity.fields.join(",")))
        .collect()
}

#[test]
fn languages_follow_file_names() {
    for (path, language) in [
        ("db/schema.sql", Some(SchemaLanguage::SqlDdl)),
        (
            "schemas/berth.schema.json",
            Some(SchemaLanguage::JsonSchema),
        ),
        ("avro/berth.avsc", Some(SchemaLanguage::Avro)),
        ("api/openapi.yaml", Some(SchemaLanguage::OpenApi)),
        ("models/staging.yml", Some(SchemaLanguage::Dbt)),
        (
            "harbour/models.py",
            Some(SchemaLanguage::PythonOrm),
        ),
        ("harbour/views.py", None),
        ("config.yml", None),
        ("data/berths.json", None),
    ] {
        assert_eq!(
            SchemaLanguage::of(Path::new(path)),
            language,
            "{path}"
        );
    }
}

#[test]
fn ddl_columns_skip_constraints_comments_and_nested_parentheses() {
    let schema = extract::ddl(
        "-- harbour\nCREATE TABLE IF NOT EXISTS public.\"berth\" (\n  id \
         integer PRIMARY KEY,\n  length numeric(6, 2) /* metres */,\n  \
         CONSTRAINT berth_length CHECK (length > 0)\n);\ncreate table vessel \
         (name text, berth_id int references berth(id));",
    )
    .unwrap();
    assert_eq!(names(&schema), [
        "public.berth(id,length)",
        "vessel(name,berth_id)"
    ]);
}

#[test]
fn brace_languages_record_top_level_fields() {
    let proto = extract::protobuf(
        "message Berth {\n  int32 id = 1;\n  repeated string tags = 2;\n  \
         message Inner { int32 x = 1; }\n}\n",
    )
    .unwrap();
    assert_eq!(names(&proto), ["Berth(id,tags)"]);
    let graphql = extract::graphql(
        "type Berth {\n  id: ID!\n  vessels(first: Int): [Vessel]\n}\nenum \
         Kind { A }\n",
    )
    .unwrap();
    assert_eq!(names(&graphql), ["Berth(id,vessels)"]);
    let prisma = extract::prisma(
        "model Berth {\n  id Int @id\n  name String\n  @@index([name])\n}\n",
    )
    .unwrap();
    assert_eq!(names(&prisma), ["Berth(id,name)"]);
}

#[test]
fn structured_languages_record_definitions() {
    let json = extract::json_schema(
        r#"{"title":"Berth","properties":{"id":{}},"$defs":{"Vessel":{"properties":{"name":{}}}}}"#,
        "berth",
    )
    .unwrap();
    assert_eq!(names(&json), ["Berth(id)", "Vessel(name)"]);
    let avro = extract::avro(
        r#"{"type":"record","name":"Berth","namespace":"h","fields":[{"name":"id","type":"int"},{"name":"vessel","type":{"type":"record","name":"Vessel","fields":[{"name":"name","type":"string"}]}}]}"#,
    )
    .unwrap();
    assert_eq!(names(&avro), [
        "h.Berth(id,vessel)",
        "Vessel(name)"
    ]);
    let openapi = extract::openapi(
        "openapi: 3.1.0\ncomponents:\n  schemas:\n    Berth:\n      \
         properties:\n        id: {}\n",
    )
    .unwrap();
    assert_eq!(names(&openapi), ["Berth(id)"]);
    let dbt = extract::dbt(
        "version: 2\nmodels:\n  - name: berths\n    columns:\n      - name: \
         berth_id\n",
    )
    .unwrap();
    assert_eq!(names(&dbt), ["berths(berth_id)"]);
    let xsd = extract::xsd(
        r#"<xs:schema xmlns:xs="http://www.w3.org/2001/XMLSchema"><xs:complexType name="Berth"><xs:sequence><xs:element name="id"/></xs:sequence><xs:attribute name="kind"/></xs:complexType></xs:schema>"#,
    )
    .unwrap();
    assert_eq!(names(&xsd), ["Berth(id,kind)"]);
}

#[test]
fn python_models_are_read_without_running_them() {
    let schema =
        extract::orm(
            "from django.db import models\n\nclass Berth(models.Model):\n    \
             number = models.IntegerField()\n    harbour = \
             models.ForeignKey('Harbour', on_delete=models.CASCADE)\n\n    \
             def __str__(self):\n        return self.number\n\nclass \
             Vessel(Base):\n    __tablename__ = 'vessel'\n    id = \
             Column(Integer)\n    name: Mapped[str] = \
             mapped_column(String)\n\nclass Helper:\n    x = Column(1)\n",
        )
        .unwrap();
    assert_eq!(names(&schema), [
        "Berth(number,harbour)",
        "Vessel(id,name)"
    ]);
}
