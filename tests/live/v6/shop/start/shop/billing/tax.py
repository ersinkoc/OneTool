"""Tax."""


RATES = {"normal": 21, "reduced": 9}


def tax(cents, kind="normal"):
    """Return the tax on an amount, rounded half up."""
    return (cents * RATES[kind] + 50) // 100
