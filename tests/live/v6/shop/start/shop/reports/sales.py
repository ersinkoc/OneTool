"""Sales report."""


def per_day(orders):
    """Return the sales of each day."""
    days = {}
    for order in orders:
        days[order["date"]] = days.get(order["date"], 0) + order["value"]
    return days
