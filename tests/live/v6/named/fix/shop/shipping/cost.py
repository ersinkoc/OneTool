"""Shipping cost."""


FREE_FROM = 5000
STANDARD = 495


def cost(value):
    """Return the shipping cost for goods of this value."""
    return 0 if value >= FREE_FROM else STANDARD
