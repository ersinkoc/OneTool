"""Addresses."""
from shop.common.text import tidy


def lines(customer):
    """Return the address, one entry per line."""
    place = f"{tidy(customer['postcode']).upper()} {customer['city']}"
    return [customer["name"], customer["street"], place]
