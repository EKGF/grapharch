#!/usr/bin/env bash
# Regenerate crates/grapharch-known-vocabularies/ontology/known-vocabulary-digests.ttl: retrieve every
# official distribution listed in known-vocabularies.ttl and record its
# RDFC-1.0 canonical hash and term digests. It lists every address that is not
# available or has changed, and then exits with 1. A maintainer tool that needs the
# network; builds never run it and read only the committed result.
set -u -o pipefail

root=$(git -C "$(dirname "$0")" rev-parse --show-toplevel) || {
    printf 'not inside the GraphArch repository\n' >&2
    exit 1
}
if ! cargo run --quiet --manifest-path "$root/Cargo.toml" \
    --package grapharch-known-vocabularies --features refresh \
    --example refresh-known-vocabularies; then
    printf 'The known vocabularies are not all as recorded; review the list above and the diff.\n' >&2
    exit 1
fi
printf 'Every known vocabulary is as recorded.\n'
