"""Order numbers."""


def order_number(year, count):
    """Return a number such as 2026-00042."""
    return f"{year}-{count:05}"
