//! Names, re-exports and their limits.
use {
    super::{Context, Resolution, Symbols},
    anyhow::Result,
};

#[test]
fn cyclic_glob_reexports_resolve_without_growing_paths() -> Result<()> {
    let root = "crate-root";
    let mut symbols = Symbols::default();
    symbols.root(root.into(), "example".into(), "library".into())?;
    for module in ["first", "second"] {
        symbols.symbol(
            root.into(),
            format!("example::{module}"),
            "module".into(),
            module.into(),
        )?;
    }
    symbols.symbol(
        root.into(),
        "example::second::Item".into(),
        "struct".into(),
        "item".into(),
    )?;
    symbols.import(
        root.into(),
        "example".into(),
        "*".into(),
        "first".into(),
    )?;
    symbols.import(
        root.into(),
        "example::first".into(),
        "*".into(),
        "crate::second".into(),
    )?;
    symbols.import(
        root.into(),
        "example::second".into(),
        "*".into(),
        "crate::first".into(),
    )?;
    let context = Context {
        root:      root.into(),
        scope:     "example".into(),
        self_type: None,
    };
    let Resolution::Item(target) = symbols.resolve("Item", &context)? else {
        panic!("Item is documented")
    };
    assert_eq!(target.id, "item");
    assert!(matches!(
        symbols.resolve("Missing", &context)?,
        Resolution::Missing
    ));
    Ok(())
}
/// A crate that imports from another, with one private item.
fn harbour() -> Result<(Symbols, Context)> {
    let mut symbols = Symbols::default();
    symbols.root("root".into(), "harbour".into(), "library".into())?;
    for name in ["crate::made::Ship", "sea::Tide"] {
        symbols.import(
            "root".into(),
            "harbour".into(),
            name.rsplit("::").next().unwrap().into(),
            name.into(),
        )?;
    }
    symbols.dependency("root", "sea")?;
    symbols.root("charts".into(), "charts".into(), "library".into())?;
    symbols.symbol(
        "charts".into(),
        "charts".into(),
        "library".into(),
        "charts".into(),
    )?;
    assert!(symbols.undocumented("root", "harbour::Berth"));
    assert!(symbols.undocumented("root", "harbour::Berth::moor"));
    let context = Context {
        root:      "root".into(),
        scope:     "harbour".into(),
        self_type: Some("harbour::Berth".into()),
    };
    Ok((symbols, context))
}

#[test]
fn an_item_that_is_not_public_is_known_to_exist() -> Result<()> {
    let (symbols, context) = harbour()?;
    for reference in ["Berth", "crate::Berth", "Self"] {
        let Resolution::Undocumented(name) =
            symbols.resolve(reference, &context)?
        else {
            panic!("{reference} exists")
        };
        assert_eq!(name, "harbour::Berth");
    }
    assert!(matches!(
        symbols.resolve("Self::moor()", &context)?,
        Resolution::Undocumented(name) if name == "harbour::Berth::moor"
    ));
    // A macro may make what a crate imports.
    assert!(matches!(
        symbols.resolve("Ship", &context)?,
        Resolution::Undocumented(name) if name == "crate::made::Ship"
    ));
    assert!(matches!(
        symbols.resolve("Self::sail", &context)?,
        Resolution::Missing
    ));
    Ok(())
}

#[test]
fn an_item_of_another_crate_is_told_from_a_missing_one() -> Result<()> {
    let (symbols, context) = harbour()?;
    for (reference, origin) in [
        ("Tide", "sea"),
        ("Tide::rise", "sea"),
        ("sea::wave::Wave", "sea"),
        ("std::sync::Arc", "std"),
        ("sea", "sea"),
        ("Vec", "std"),
        ("u64", "std"),
        ("Option::Some", "std"),
    ] {
        let Resolution::External(name) =
            symbols.resolve(reference, &context)?
        else {
            panic!("{reference} is of another crate")
        };
        assert_eq!(name, origin, "{reference}");
    }
    // Another crate of the repository is documented here.
    assert!(matches!(
        symbols.resolve("charts", &context)?,
        Resolution::Item(target) if target.id == "charts"
    ));
    for reference in ["charts::Sound", "lake::Wave", "Wave", "crate::sea::Wave"]
    {
        assert!(
            matches!(
                symbols.resolve(reference, &context)?,
                Resolution::Missing
            ),
            "{reference} names nothing"
        );
    }
    Ok(())
}

#[test]
fn alternatives_for_different_configurations_are_one_item() -> Result<()> {
    let (mut symbols, context) = harbour()?;
    for (kind, id) in [("struct", "unix"), ("struct", "windows")] {
        symbols.symbol(
            "root".into(),
            "harbour::Socket".into(),
            kind.into(),
            id.into(),
        )?;
    }
    assert!(matches!(
        symbols.resolve("Socket", &context)?,
        Resolution::Item(target) if target.id == "unix"
    ));
    symbols.symbol(
        "root".into(),
        "harbour::Socket".into(),
        "function".into(),
        "function".into(),
    )?;
    assert!(symbols.resolve("Socket", &context).is_err());
    assert!(matches!(
        symbols.resolve("struct@Socket", &context)?,
        Resolution::Item(_)
    ));
    Ok(())
}
