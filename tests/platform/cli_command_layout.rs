#[test]
fn command_line_parser_fits_on_a_bounded_stack() {
    const STACK_BYTES: usize = 768 * 1024;
    std::thread::Builder::new()
        .name("command-line-parser".into())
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
                    "book-worker",
                    "compile",
                    "--root",
                    ".",
                    "--main",
                    "book.typ",
                    "--watch-parent",
                ])
                .is_ok()
            );
            assert!(Cli::try_parse_from(["grapharch", "publication"]).is_err());
        })
        .expect("start parser thread")
        .join()
        .expect("parse with a bounded stack");
}
