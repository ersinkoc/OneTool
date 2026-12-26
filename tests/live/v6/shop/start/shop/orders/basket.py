"""Baskets."""


def merge(lines):
    """Join lines of the same product."""
    rows = {}
    for row in lines:
        found = rows.setdefault(row["sku"], {**row, "quantity": 0})
        found["quantity"] += row["quantity"]
    return list(rows.values())
