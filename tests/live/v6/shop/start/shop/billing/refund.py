"""Refunds."""


def refund(paid, returned):
    """Return what the customer gets back."""
    return min(paid, returned)
