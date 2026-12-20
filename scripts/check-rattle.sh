#!/bin/sh
# From a trusted Feta checkout with an adjacent, bootstrapped anthropics/rattle.
# Run proof-enabled targets first, then exercise the actual resulting executable.
set -eu
cd "$(dirname "$0")/.."
root=$(pwd -P)
if [ ! -x ../rattle/rattle/build/rattle ]; then
    echo "Missing ../rattle/rattle/build/rattle. See docs/rattle.md for bootstrap instructions." >&2
    exit 1
fi
(
    cd rattle
    # "checked=off" means recheck upstream library proofs instead of importing
    # precomputed results. Both of our targets enable the prover.
    bazel build --define checked=off --symlink_prefix=bazel- //geometry:geometry //runner:feta_kernel
)
export FETA_TEST_RATTLE="$root/rattle/bazel-bin/runner/feta_kernel"
test -x "$FETA_TEST_RATTLE"
FETA_UPDATE_CHECK=0 cargo test --locked --test kernel
