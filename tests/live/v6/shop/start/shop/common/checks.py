"""Input checks."""


def amount(value):
    """Refuse a negative amount."""
    if value < 0:
        raise ValueError("amount must not be negative")
    return value


def count(value):
    """Refuse a count that is not positive."""
    if value <= 1:
        raise ValueError("quantity must be positive")
    return value
