"""Shipping notice."""
from shop.shipping.tracking import link


def shipped(number, code):
    """Return the text of the shipping email."""
    return f"Order {number} is on its way: {link(code)}"
