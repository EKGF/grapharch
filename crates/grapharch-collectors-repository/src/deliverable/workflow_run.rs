//! Publish commands in a workflow step's `run` script, recognised by their
//! words; the script is never executed.
use {
    super::{
        image::ImageReference,
        model::RepositoryPath,
        workflow::{Expressions, Signal},
    },
    grapharch_core::repository::package::Ecosystem,
};

/// Most commands examined per script.
const MAX_COMMANDS: usize = 512;

/// Flags of `gh release create|upload` that take a value.
const GH_VALUE_FLAGS: &[&str] = &[
    "--title",
    "-t",
    "--notes",
    "-n",
    "--notes-file",
    "-F",
    "--target",
    "--repo",
    "-R",
    "--discussion-category",
    "--notes-start-tag",
];

/// The publish signals of `script`, run in `directory`.
pub(super) fn signals(
    script: &str,
    directory: Option<RepositoryPath>,
    expressions: &Expressions<'_>,
) -> Vec<(Signal, String)> {
    let mut out = Vec::new(); // bounded: MAX_COMMANDS.
    let joined = script.replace("\\\n", " ");
    for line in joined.lines() {
        let mut here = directory.clone();
        for command in line
            .split(['|', ';', '&', '('])
            .map(str::trim)
            .filter(|c| !c.is_empty() && !c.starts_with('#'))
            .take(MAX_COMMANDS)
        {
            let words: Vec<String> = command
                .split_whitespace()
                .map(|w| w.trim_matches(|c| c == '"' || c == '\'').to_owned())
                .take(64)
                .collect(); // bounded: 64 words per command.
            // Redirections such as `2>&1` are not arguments.
            let words: Vec<&str> = words
                .iter()
                .map(String::as_str)
                .filter(|word| {
                    !word
                        .trim_start_matches(|c: char| c.is_ascii_digit())
                        .starts_with(['>', '<'])
                })
                .collect();
            if let ["cd", target, ..] = words.as_slice() {
                here = expressions
                    .resolve(target)
                    .and_then(|t| RepositoryPath::join(here.as_ref(), &t).ok());
                continue;
            }
            if out.len() < MAX_COMMANDS {
                out.extend(command_signals(
                    &words,
                    here.as_ref(),
                    expressions,
                ));
            }
        }
    }
    out
}

fn command_signals(
    words: &[&str],
    directory: Option<&RepositoryPath>,
    expressions: &Expressions<'_>,
) -> Vec<(Signal, String)> {
    let publish = |ecosystem, package: Option<String>| {
        Signal::Publish { ecosystem, directory: directory.cloned(), package }
    };
    let command = words.join(" ");
    if words.contains(&"--dry-run") {
        return Vec::new();
    }
    match words {
        ["cargo", "publish", rest @ ..] => {
            let package = flag_value(rest, &["-p", "--package"]);
            vec![(
                publish(Ecosystem::Cargo, package),
                format!("runs {command}"),
            )]
        },
        ["npm" | "pnpm" | "yarn", "publish", ..] |
        ["yarn", "npm", "publish", ..] => {
            vec![(
                publish(Ecosystem::Npm, None),
                format!("runs {command}"),
            )]
        },
        ["twine", "upload", ..] |
        [
            "uv" | "poetry" | "maturin" | "flit" | "hatch" | "pdm",
            "publish",
            ..,
        ] => {
            vec![(
                publish(Ecosystem::PyPI, None),
                format!("runs {command}"),
            )]
        },
        ["mvn" | "./mvnw", rest @ ..] if rest.contains(&"deploy") => {
            vec![(Signal::Maven, format!("runs {command}"))]
        },
        ["gradle" | "./gradlew", rest @ ..]
            if rest.iter().any(|w| w.starts_with("publish")) =>
        {
            vec![(Signal::Maven, format!("runs {command}"))]
        },
        ["docker", "push", reference, ..] |
        ["docker", "image", "push", reference, ..] => {
            expressions
                .resolve(reference)
                .and_then(|r| ImageReference::parse(&r).ok())
                .map(|image| {
                    (
                        Signal::Image { image, dockerfile: None },
                        format!("runs {command}"),
                    )
                })
                .into_iter()
                .collect()
        },
        ["docker", "buildx", "build", rest @ ..]
            if rest.contains(&"--push") =>
        {
            let file = flag_value(rest, &["-f", "--file"])
                .and_then(|f| RepositoryPath::try_new(&f).ok());
            tags(rest)
                .filter_map(|tag| expressions.resolve(tag))
                .filter_map(|tag| ImageReference::parse(&tag).ok())
                .map(|image| {
                    (
                        Signal::Image { image, dockerfile: file.clone() },
                        format!("runs {command}"),
                    )
                })
                .collect()
        },
        ["gh", "release", "create" | "upload", _tag, rest @ ..] => {
            let mut out = Vec::new(); // bounded: 64 words.
            let mut skip = false;
            for word in rest {
                if skip {
                    skip = false;
                } else if word.starts_with('-') {
                    skip = GH_VALUE_FLAGS.contains(word);
                } else {
                    let pattern = word.split('#').next().unwrap_or(word);
                    out.push((
                        Signal::ReleaseAsset { pattern: pattern.to_owned() },
                        format!("runs gh release {}", words[2]),
                    ));
                }
            }
            out
        },
        _ => Vec::new(),
    }
}

fn flag_value(words: &[&str], flags: &[&str]) -> Option<String> {
    words.iter().enumerate().find_map(|(index, word)| {
        if flags.contains(word) {
            return words.get(index + 1).map(|v| (*v).to_owned());
        }
        flags.iter().find_map(|flag| {
            word.strip_prefix(&format!("{flag}=")).map(str::to_owned)
        })
    })
}

fn tags<'a>(words: &'a [&'a str]) -> impl Iterator<Item = &'a str> {
    words.iter().enumerate().filter_map(|(index, word)| {
        match *word {
            "-t" | "--tag" => words.get(index + 1).copied(),
            other => other.strip_prefix("--tag="),
        }
    })
}
