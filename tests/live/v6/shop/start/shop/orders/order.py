"""Orders."""


def goods(lines):
    """Return the value of all lines."""
    return sum(row["price"] * row["quantity"] for row in lines)
