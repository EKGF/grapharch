//! Names, re-exports and their limits.
use {
    super::{Context, Nearby, Resolution, Symbols},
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
        let Resolution::External(item) =
            symbols.resolve(reference, &context)?
        else {
            panic!("{reference} is of another crate")
        };
        assert_eq!(item.krate(), origin, "{reference}");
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
    assert!(matches!(
        symbols.resolve("Socket", &context)?,
        Resolution::Ambiguous(targets) if targets.len() == 2
    ));
    assert!(matches!(
        symbols.resolve("struct@Socket", &context)?,
        Resolution::Item(_)
    ));
    Ok(())
}

/// `harbour`, with documented items of both crates.
fn documented(items: &[(&str, &str, &str)]) -> Result<(Symbols, Context)> {
    let (mut symbols, context) = harbour()?;
    for (root, name, kind) in items {
        symbols.symbol(
            (*root).into(),
            (*name).into(),
            (*kind).into(),
            (*name).into(),
        )?;
    }
    Ok((symbols, context))
}

#[test]
fn one_name_exported_for_each_platform_is_one_item() -> Result<()> {
    let (mut symbols, context) = documented(&[
        ("root", "harbour::unix::Socket", "struct"),
        ("root", "harbour::windows::Socket", "struct"),
        ("root", "harbour::unix::Socket::close", "method"),
        (
            "root",
            "harbour::windows::Socket::close",
            "method",
        ),
    ])?;
    for module in ["unix", "windows"] {
        symbols.import(
            "root".into(),
            "harbour".into(),
            "Socket".into(),
            format!("{module}::Socket"),
        )?;
    }
    for (reference, name) in [
        ("Socket", "harbour::unix::Socket"),
        ("Socket::close", "harbour::unix::Socket::close"),
    ] {
        assert!(matches!(
            symbols.resolve(reference, &context)?,
            Resolution::Item(target) if target.name == name
        ));
    }
    Ok(())
}

#[test]
fn a_member_is_found_through_an_alias_of_its_type() -> Result<()> {
    let (mut symbols, context) = documented(&[
        ("root", "harbour::depths::Fault", "enum"),
        (
            "root",
            "harbour::depths::Fault::Shallow",
            "variant",
        ),
        ("root", "harbour::Problem", "type alias"),
        ("root", "harbour::Weather", "type alias"),
    ])?;
    symbols.alias("root", "harbour::Problem", "depths::Fault")?;
    symbols.alias("root", "harbour::Weather", "sea::Storm")?;
    assert!(matches!(
        symbols.resolve("Problem::Shallow", &context)?,
        Resolution::Item(target)
            if target.name == "harbour::depths::Fault::Shallow"
    ));
    assert!(matches!(
        symbols.resolve("Problem::Deep", &context)?,
        Resolution::Missing
    ));
    assert!(matches!(
        symbols.resolve("Weather::Calm", &context)?,
        Resolution::External(item) if item.krate() == "sea"
    ));
    Ok(())
}

#[test]
fn a_name_out_of_scope_leads_to_the_only_item_it_can_mean() -> Result<()> {
    let (mut symbols, context) = documented(&[
        ("root", "harbour::cranes::Crane", "struct"),
        ("root", "harbour::cranes::Crane::lift", "method"),
        ("root", "harbour::cranes::Hook", "struct"),
        ("root", "harbour::nets::Hook", "struct"),
        ("root", "harbour::nets::sea", "module"),
        ("charts", "charts::maps::Sound", "struct"),
        ("charts", "charts::maps::Crane", "struct"),
        ("charts", "charts::Mark", "enum"),
        ("charts", "charts::Mark::Sound", "variant"),
    ])?;
    symbols.import(
        "root".into(),
        "harbour".into(),
        "Lift".into(),
        "cranes::Crane".into(),
    )?;
    symbols.undocumented("root", "harbour::cranes::Rope");
    // Rustdoc resolves no path to a crate that is not a dependency.
    assert!(matches!(
        symbols.nearby("Sound", &context),
        Nearby::One { path: None, .. }
    ));
    symbols.dependency("root", "charts")?;
    for (reference, name, written) in [
        // Its own crate comes before the others.
        (
            "Crane",
            "harbour::cranes::Crane",
            "crate::cranes::Crane",
        ),
        (
            "crate::old::Crane::lift()",
            "harbour::cranes::Crane::lift",
            "crate::cranes::Crane::lift",
        ),
        (
            "Sound",
            "charts::maps::Sound",
            "charts::maps::Sound",
        ),
        (
            "cranes::Crane",
            "harbour::cranes::Crane",
            "crate::cranes::Crane",
        ),
        (
            "lift",
            "harbour::cranes::Crane::lift",
            "crate::cranes::Crane::lift",
        ),
    ] {
        let Nearby::One { target, path } = symbols.nearby(reference, &context)
        else {
            panic!("{reference} can mean one item")
        };
        assert_eq!(
            (target.name.as_str(), path.as_deref()),
            (name, Some(written))
        );
    }
    assert!(matches!(
        symbols.nearby("Hook", &context),
        Nearby::Several { names, count: 2 }
            if names == ["harbour::cranes::Hook", "harbour::nets::Hook"]
    ));
    assert!(matches!(
        symbols.nearby("Rope", &context),
        Nearby::Undocumented(name) if name == "harbour::cranes::Rope"
    ));
    // A dependency is not the module of its name, and a module that has moved
    // is not looked for.
    for reference in [
        "sea",
        "crate::old::lift",
        "Anchor",
        "Crane::drop",
        "machine::Crane",
    ] {
        assert!(
            matches!(
                symbols.nearby(reference, &context),
                Nearby::Nowhere
            ),
            "{reference}"
        );
    }
    Ok(())
}

#[test]
fn what_a_module_includes_may_exist() -> Result<()> {
    let mut symbols = Symbols::default();
    symbols.root("r".into(), "harbour".into(), "library".into())?;
    symbols.symbol(
        "r".into(),
        "harbour::tables".into(),
        "module".into(),
        "tables".into(),
    )?;
    symbols.includes("r", "harbour::tables");
    symbols.import(
        "r".into(),
        "harbour".into(),
        "*".into(),
        "crate::tables".into(),
    )?;
    let context = |scope: &str| {
        Context {
            root:      "r".into(),
            scope:     scope.into(),
            self_type: None,
        }
    };
    let resolve = |name: &str, scope: &str| {
        symbols
            .resolve(name, &context(scope))
            .map(|found| matches!(found, Resolution::Undocumented(_)))
    };
    assert!(resolve("DEPTHS", "harbour::tables")?);
    assert!(resolve("crate::tables::DEPTHS", "harbour")?);
    // A glob import does not make every name of a crate uncertain.
    assert!(!resolve("DEPTHS", "harbour")?);
    Ok(())
}

#[test]
fn a_glob_import_does_not_lead_to_itself() -> Result<()> {
    let (mut symbols, context) = harbour()?;
    // From a dependency, and from items that no source shows.
    for path in ["sea::wave", "sea::wind", "Knot", "Sail", "Mast", "Hull"] {
        symbols.import(
            "root".into(),
            "harbour".into(),
            "*".into(),
            path.into(),
        )?;
    }
    for reference in ["std::sync::Arc", "sea::Tide", "Tide"] {
        assert!(
            matches!(
                symbols.resolve(reference, &context)?,
                Resolution::External(_)
            ),
            "{reference}"
        );
    }
    assert!(matches!(
        symbols.resolve("Berth", &context)?,
        Resolution::Undocumented(_)
    ));
    Ok(())
}
