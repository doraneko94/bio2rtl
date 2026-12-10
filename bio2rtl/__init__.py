__all__ = ["recover_seedless_dhir", "compare_normalized_inventory"]


def __getattr__(name):
    if name in __all__:
        from . import recover_seedless
        return getattr(recover_seedless, name)
    raise AttributeError(name)
