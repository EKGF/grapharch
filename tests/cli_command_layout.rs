#[test]
fn publication_command_keeps_backend_options_indirect() {
    // Windows PathBuf is larger than Unix PathBuf. Keep CLI alternatives
    // bounded on both platforms instead of suppressing large_enum_variant.
    assert!(
        std::mem::size_of::<grapharch::publication::app::cli::PublicationCommand>(
        ) <= 336,
        "publication backend configuration must not inflate every command"
    );
}

#[test]
fn revision_build_future_is_bounded() {
    let request = grapharch::publication::app::revision_build::BuildRequest {
        git_repository:     String::new(),
        git_commit:         String::new(),
        definitions:        std::path::PathBuf::new(),
        definitions_commit: String::new(),
        project:            String::new(),
        targets:            Vec::new(),
        all_targets:        false,
        generator_revision: String::new(),
        publication_url:
            grapharch::publication::core::publication_url::PublicationUrl::try_new(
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
