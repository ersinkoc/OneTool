"""Customer lookup."""
from shop.common.text import tidy


def by_name(customers, name):
    """Return customers with this name."""
    return [row for row in customers if tidy(row["name"]) == tidy(name)]
