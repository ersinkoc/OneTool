"""Payment reminders."""


def level(days):
    """Return the reminder level after so many days."""
    return 0 if days <= 14 else 1 if days <= 28 else 2
