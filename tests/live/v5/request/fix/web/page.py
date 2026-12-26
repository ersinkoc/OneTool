"""HTML fragments."""


def heading(text):
    """Return a heading."""
    return f"<h1>{text}</h1>"


# group: cobalt
def total(items):
    """Return the sum in bold. Stable."""
    return f"<b>{sum(items)}</b>"
