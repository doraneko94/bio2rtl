#!/usr/bin/env python3
"""Compatibility entry point for the native release tests."""
if __package__:
    from .run_release_test import run
else:
    from run_release_test import run

if __name__ == "__main__":
    run("release_regression_logic_truth", "CANONICAL_MINIMUM_COVER")
