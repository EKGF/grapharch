#[test]
fn publication_command_keeps_backend_options_indirect() {
    // Windows PathBuf is larger than Unix PathBuf. Keep CLI alternatives
    // bounded on both platforms instead of suppressing large_enum_variant.
    assert!(
        std::mem::size_of::<grapharch::cli::publication::PublicationCommand>() <=
            336,
        "publication backend configuration must not inflate every command"
    );
}

#[test]
fn revision_build_future_is_bounded() {
    let request = grapharch::app::revision_build::BuildRequest {
        git_repository:     String::new(),
        git_commit:         String::new(),
        definitions:        std::path::PathBuf::new(),
        definitions_commit: String::new(),
        project:            String::new(),
        targets:            Vec::new(),
        all_targets:        false,
        generator_revision: String::new(),
        publication_url:
            grapharch_core::publication_url::PublicationUrl::try_new(
                "https://example.org/",
            )
            .unwrap(),
        edition:            None,
        git_cache:          std::path::PathBuf::new(),
        output_root:        std::path::PathBuf::new(),
    };
    let size = std::mem::size_of_val(&request.build());
    assert!(
        size <= 16 * 1024,
        "revision build future occupies {size} bytes"
    );
}

#[test]
fn publication_parser_fits_on_a_bounded_stack() {
    const STACK_BYTES: usize = 768 * 1024;
    std::thread::Builder::new()
        .name("publication-parser".into())
        .stack_size(STACK_BYTES)
        .spawn(|| {
            use {clap::Parser, grapharch::cli::Cli};

            let version = Cli::try_parse_from(["grapharch", "--version"])
                .err()
                .expect("Clap exits with its version display");
            assert_eq!(
                version.kind(),
                clap::error::ErrorKind::DisplayVersion
            );

            assert!(
                Cli::try_parse_from([
                    "grapharch",
                    "publication",
                    "compile-book",
                    "--root",
                    ".",
                    "--main",
                    "book.typ",
                    "--watch-parent",
                ])
                .is_ok()
            );
        })
        .expect("start parser thread")
        .join()
        .expect("parse with a bounded stack");
}

fn grapharch(arguments: &[&str]) -> std::process::Output {
    std::process::Command::new(env!("CARGO_BIN_EXE_grapharch"))
        .args(arguments)
        .output()
        .expect("run grapharch")
}

#[test]
fn the_main_help_shows_only_the_commands_to_start_with() {
    for arguments in [&["--help"][..], &["-h"], &["help"]] {
        let output = grapharch(arguments);
        assert!(output.status.success(), "{arguments:?}");
        let help = String::from_utf8(output.stdout).unwrap();
        let commands: Vec<_> = help
            .lines()
            .skip_while(|line| *line != "Commands:")
            .skip(1)
            .take_while(|line| !line.is_empty())
            // The lines of a description that goes on are indented further.
            .filter(|line| !line.starts_with("   "))
            .filter_map(|line| line.split_whitespace().next())
            .collect();
        assert_eq!(commands, ["build", "serve", "help"], "{help}");
        assert!(!help.contains("publication"), "{help}");
    }
}

#[test]
fn the_publication_command_still_runs() {
    for arguments in [
        &["publication", "--help"][..],
        &["help", "publication"],
        &["publication", "build-site", "--help"],
    ] {
        let output = grapharch(arguments);
        assert!(output.status.success(), "{arguments:?}");
        let help = String::from_utf8(output.stdout).unwrap();
        assert!(help.contains("grapharch publication"), "{help}");
    }
    let output = grapharch(&["publication", "no-such-command"]);
    assert_eq!(output.status.code(), Some(2));
}
