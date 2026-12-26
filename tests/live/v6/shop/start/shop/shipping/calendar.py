"""Delivery days."""


def delivers(weekday):
    """Tell whether parcels go out, Monday being 0."""
    return weekday < 6
