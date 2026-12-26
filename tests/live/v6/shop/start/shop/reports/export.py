"""Exports."""


def csv(rows):
    """Return rows as lines with semicolons."""
    return "\n".join(";".join(map(str, row)) for row in rows)
