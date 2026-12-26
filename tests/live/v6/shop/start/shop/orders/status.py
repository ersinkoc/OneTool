"""Order status."""


STEPS = ["new", "paid", "packed", "sent"]


def following(step):
    """Return the step after this one, or None."""
    place = STEPS.index(step) + 1
    return STEPS[place] if place < len(STEPS) else None
