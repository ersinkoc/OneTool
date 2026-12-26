"""Amounts in whole cents."""


def show(cents):
    """Return an amount such as 12.50."""
    return f"{cents // 100}.{cents % 100:02}"
