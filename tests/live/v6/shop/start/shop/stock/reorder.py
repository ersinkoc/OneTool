"""Reordering."""


def wanted(level, target):
    """Return how many pieces to order."""
    return max(0, target - level)
