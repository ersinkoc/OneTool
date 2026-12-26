"""Discounts."""


def percent(cents, off):
    """Take a percentage off, rounded in favor of the shop."""
    return cents - cents * off // 100
