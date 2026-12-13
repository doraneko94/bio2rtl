#!/usr/bin/env python3
"""Compatibility entry point for the Rust analyze-observed-packed-bits command."""
if __name__ == "__main__":
    if __package__:
        from ._rust import run
    else:
        from _rust import run
    run("analyze-observed-packed-bits")
