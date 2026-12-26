"""Shelf labels."""
from shop.common.money import show


def shelf(product):
    """Return the text of a shelf label."""
    return f"{product['name']} {show(product['price'])}"
