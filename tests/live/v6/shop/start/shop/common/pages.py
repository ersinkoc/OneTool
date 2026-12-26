"""Paging."""


def page(items, number, size=20):
    """Return one page, counted from 1."""
    start = (number - 1) * size
    return items[start:start + size]
