#!/usr/bin/env python3
"""Compatibility entry point for the Rust verify-history-structure command."""
if __name__ == "__main__":
    if __package__:
        from ._rust import run
    else:
        from _rust import run
    run("verify-history-structure")
