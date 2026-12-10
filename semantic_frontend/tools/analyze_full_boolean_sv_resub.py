#!/usr/bin/env python3
"""Compatibility entry point for the Rust analyze-full-boolean-sv-resub command."""
if __name__ == "__main__":
    if __package__:
        from ._rust import run
    else:
        from _rust import run
    run("analyze-full-boolean-sv-resub")
