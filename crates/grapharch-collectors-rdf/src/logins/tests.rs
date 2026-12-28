use {super::*, anyhow::Context};

const ENDPOINT: &str = "https://data.example.org/sparql";
const SECRET: &str = "made-up-secret";

fn environment(values: &[(&str, &str)]) -> EndpointLogins {
    EndpointLogins::layered(
        values
            .iter()
            .map(|(name, value)| (format!("{PREFIX}{name}"), (*value).into())),
        Ok(Vec::new()),
    )
}

fn sent(value: &str, endpoint: &str) -> Option<String> {
    environment(&[("A", value)])
        .of(&Url::parse(endpoint).unwrap())
        .unwrap()
        .map(|login| login.authorization().to_str().unwrap().to_owned())
}

#[test]
fn both_kinds_of_login_are_read() {
    for (value, expected) in [
        (
            format!("{ENDPOINT} bearer {SECRET}"),
            "Bearer made-up-secret",
        ),
        (
            format!("  {ENDPOINT}   Bearer  {SECRET} "),
            "Bearer made-up-secret",
        ),
        // me:pass word:2
        (
            format!("{ENDPOINT} basic me:pass word:2"),
            "Basic bWU6cGFzcyB3b3JkOjI=",
        ),
    ] {
        assert_eq!(sent(&value, ENDPOINT).as_deref(), Some(expected));
    }
}

#[test]
fn only_the_same_address_gets_a_login() {
    let value = format!("{ENDPOINT} bearer {SECRET}");
    for same in [
        "https://DATA.example.org/sparql",
        "https://data.example.org:443/sparql",
        "https://data.example.org/a/../sparql",
    ] {
        assert!(sent(&value, same).is_some(), "{same}");
    }
    for other in [
        "http://data.example.org/sparql",
        "https://data.example.org:8443/sparql",
        "https://data.example.org/",
        "https://data.example.org/sparql/",
        "https://data.example.org/SPARQL",
        "https://data.example.org/sparql/update",
        "https://data.example.org.attacker.example/sparql",
        "https://example.org/sparql",
    ] {
        assert_eq!(sent(&value, other), None, "{other}");
    }
}

#[test]
fn a_login_leaves_this_computer_only_encrypted() -> Result<()> {
    let of = |address: &str| {
        environment(&[("A", &format!("{address} bearer {SECRET}"))])
            .of(&Url::parse(address)?)
            .map(|login| login.is_some())
    };
    for own in [
        "http://localhost:3030/ds",
        "http://127.0.0.1/ds",
        "http://[::1]:3030/ds",
    ] {
        assert!(of(own)?, "{own}");
    }
    for other in [
        "http://data.example.org/ds",
        "http://localhost.example.org/ds",
        "http://10.0.0.1/ds",
    ] {
        let error = of(other).err().context(other)?.to_string();
        assert!(
            error.contains(other) && !error.contains(SECRET),
            "{error}"
        );
    }
    Ok(())
}

/// Every message about a value that cannot be used leaves the value out.
#[test]
fn a_wrong_form_is_named_without_its_value() -> Result<()> {
    let endpoint = Url::parse(ENDPOINT)?;
    for value in [
        SECRET.to_owned(),
        String::new(),
        format!("bearer {SECRET}"),
        format!("{ENDPOINT} {SECRET}"),
        format!("{ENDPOINT} bearer"),
        format!("{ENDPOINT} bearer {SECRET} more"),
        format!("{ENDPOINT} basic {SECRET}"),
        format!("{ENDPOINT} basic :{SECRET}"),
        format!("{ENDPOINT} digest me:{SECRET}"),
        format!("{ENDPOINT} bearer {SECRET}\u{7f}"),
        format!("{ENDPOINT}?key={SECRET} bearer {SECRET}"),
        format!("https://me:{SECRET}@data.example.org/sparql bearer x"),
        format!("ftp://data.example.org/ bearer {SECRET}"),
    ] {
        let logins = environment(&[("A", &value)]);
        assert!(logins.of(&endpoint)?.is_none());
        let doubt = logins.doubt(&endpoint).context("a warning")?;
        for text in [
            logins.refusal(&endpoint, None),
            doubt.message,
            format!("{logins:?}"),
        ] {
            assert!(text.contains("GRAPHARCH_CREDENTIAL_A"), "{text}");
            assert!(!text.contains(SECRET), "{text}");
        }
    }
    Ok(())
}

#[test]
fn a_usable_login_prints_without_its_secret() {
    let logins = environment(&[("A", &format!("{ENDPOINT} bearer {SECRET}"))]);
    let printed = format!("{logins:?}");
    assert!(printed.contains(ENDPOINT) && !printed.contains(SECRET));
    assert!(logins.doubt(&Url::parse(ENDPOINT).unwrap()).is_none());
}

/// A shell may have copied an encrypted `.env` file into the environment.
#[tokio::test]
async fn an_encrypted_copy_in_the_environment_hides_no_file() -> Result<()> {
    let folder = tempfile::tempdir()?;
    std::fs::write(
        folder.path().join(".env"),
        format!("{PREFIX}A={ENDPOINT} bearer from-the-file\n"),
    )?;
    let endpoint = Url::parse(ENDPOINT)?;
    for (value, expected) in [
        (
            "ENC[AGE:b64:AAAA]".to_owned(),
            "Bearer from-the-file",
        ),
        (format!("{ENDPOINT} bearer set"), "Bearer set"),
    ] {
        let logins = EndpointLogins::layered(
            [(format!("{PREFIX}A"), value)],
            EnvFolder::new(folder.path())
                .variables(|name| name.starts_with(PREFIX)),
        );
        let login = logins.of(&endpoint)?.context("a login")?;
        assert_eq!(login.authorization().to_str()?, expected);
        assert!(logins.doubt(&endpoint).is_none());
    }
    let alone = environment(&[("A", "ENC[AGE:b64:AAAA]")]);
    assert!(alone.refusal(&endpoint, None).contains("only a value in"));
    Ok(())
}
