"""Overdue notice."""
from shop.common.money import show


def overdue(number, cents):
    """Return the text of a payment reminder."""
    return f"Order {number}: {show(cents)} is still open."
