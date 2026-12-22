# `just jobs=N <recipe>` caps build and test parallelism for that run; unset, CARGO_BUILD_JOBS and
# NEXTEST_TEST_THREADS stay as inherited, or the CPU count.
jobs := ""
export CARGO_BUILD_JOBS := if jobs != "" { jobs } else { env_var_or_default('CARGO_BUILD_JOBS', num_cpus()) }
export NEXTEST_TEST_THREADS := if jobs != "" { jobs } else { env_var_or_default('NEXTEST_TEST_THREADS', 'num-cpus') }

# Bare `just` only lists the recipes
default:
    @just --list

# The tests. `just test`: all of them (test-all), the run done before merging to main. `just test --changed`: only the
# workspace crates changed against main and the crates that depend on them, what to run
# before sending work up for review.
test *flags:
    {{ if flags == "--changed" { "changedtests run" } else { just_executable() + " test-all " + flags } }}

# nextest runs each test in a process of its own: GUI harnesses on parallel threads crash the Vulkan loader. It runs
# no doctests, so cargo test does
# Run every test in the workspace, the UI tests also without the default features
test-all:
    cargo nextest run --workspace --no-fail-fast
    cargo nextest run -p egui_tabular --no-default-features --test ui --no-fail-fast
    cargo test --workspace --doc

lint:
    cargo fmt --check
    cargo clippy --workspace --all-targets
    cargo clippy -p egui_tabular --no-default-features --all-targets

dry-publish:
    cargo publish --workspace --exclude csv_xls_import --exclude derive_row --exclude row_spans --exclude simple --exclude tests --dry-run --allow-dirty

publish:
    cargo publish --workspace --exclude csv_xls_import --exclude derive_row --exclude row_spans --exclude simple --exclude tests
