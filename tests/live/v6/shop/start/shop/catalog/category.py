"""Categories."""


def group(products):
    """Group products by their category."""
    groups = {}
    for item in products:
        groups.setdefault(item.get("category", "other"), []).append(item)
    return groups
