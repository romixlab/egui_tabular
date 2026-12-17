# Bare `just` only lists the recipes
default:
    @just --list

# The tests. `just test`: all of them (test-all), the run done before merging to main. `just test --changed`: only the
# workspace crates changed against main and the crates that depend on them, what to run
# before sending work up for review.
test *flags:
    {{ if flags == "--changed" { "changedtests run" } else { just_executable() + " test-all " + flags } }}

test-all:
    cargo test --workspace
    cargo test -p egui_tabular --no-default-features --test ui

lint:
    cargo fmt --check
    cargo clippy --workspace --all-targets
    cargo clippy -p egui_tabular --no-default-features --all-targets

dry-publish:
    cargo publish --workspace --exclude csv_xls_import --exclude derive_row --exclude row_spans --exclude simple --exclude tests --dry-run --allow-dirty

publish:
    cargo publish --workspace --exclude csv_xls_import --exclude derive_row --exclude row_spans --exclude simple --exclude tests
