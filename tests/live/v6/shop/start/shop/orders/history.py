"""Earlier orders."""


def latest(orders):
    """Return orders from new to old."""
    return sorted(orders, key=lambda order: order["date"], reverse=True)
