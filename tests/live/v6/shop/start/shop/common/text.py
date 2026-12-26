"""Text helpers."""


def tidy(value):
    """Return text for comparing and sorting."""
    return " ".join(value.split()).lower()
