"""Stock levels."""


def available(stock, reserved):
    """Return what can still be sold."""
    return max(0, stock - reserved)
