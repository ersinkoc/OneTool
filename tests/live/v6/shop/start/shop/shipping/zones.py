"""Shipping zones."""


def zone(country):
    """Return the zone of a country code."""
    return "home" if country == "NL" else "abroad"
