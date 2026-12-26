#!/usr/bin/env bash
# Regenerate crates/grapharch-known-vocabularies/ontology/known-vocabulary-digests.ttl: retrieve every
# official distribution listed in known-vocabularies.ttl and record its
# RDFC-1.0 canonical hash and term digests. A maintainer tool that needs the
# network; builds never run it and read only the committed result.
set -u -o pipefail

root=$(git -C "$(dirname "$0")" rev-parse --show-toplevel) || {
    printf 'not inside the GraphArch repository\n' >&2
    exit 1
}
ontology="$root/crates/grapharch-known-vocabularies/ontology"
if ! cargo run --quiet --manifest-path "$root/Cargo.toml" -- publication \
    refresh-known-vocabularies \
    --registry "$ontology/known-vocabularies.ttl" \
    --output "$ontology/known-vocabulary-digests.ttl"; then
    printf 'refreshing the known vocabularies failed\n' >&2
    exit 1
fi
printf 'Updated %s; review the diff before committing.\n' \
    "$ontology/known-vocabulary-digests.ttl"
