"""Ledger."""


def balance(entries):
    """Return the sum of all entries."""
    return sum(entry["cents"] for entry in entries)
