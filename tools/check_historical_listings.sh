#!/usr/bin/env bash
# Rebuild the original text-only fixtures using the current optimizer. This
# example is not an installed compiler and provides no BIO execution verdict.
set -eu
cargo build --locked --release --features historical-fixtures --example historical-text-regression
replay="${CARGO_TARGET_DIR:-target}/release/examples/historical-text-regression"
for listing in tests/fixtures/python-listings/*/*.dis; do
    project=$(basename "$(dirname "$listing")")
    "$replay" build "$listing" -c "examples/$project/bio2rtl.toml" --build-dir "build/historical-regression/$project"
done
"$replay" check-example-signals --build-root build/historical-regression --trace-dir build/historical-traces \
    --json-out build/historical-regression/example_signal_regression.json
