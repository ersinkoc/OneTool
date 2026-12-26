"""Parcels."""


def parcels(grams, limit=20000):
    """Return how many parcels the weight needs."""
    return max(1, -(-grams // limit))
