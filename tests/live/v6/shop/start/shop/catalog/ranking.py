"""Product order."""


def cheapest(products):
    """Return products from cheap to expensive."""
    return sorted(products, key=lambda item: item["price"])
