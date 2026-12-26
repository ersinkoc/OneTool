"""Stock counts."""


def gaps(expected, counted):
    """Return the difference per product."""
    return {sku: counted.get(sku, 0) - n for sku, n in expected.items() if counted.get(sku, 0) != n}
