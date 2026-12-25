"""HTML fragments."""


def heading(text):
    """Return a heading."""
    return f"<h1>{text}</h1>"


def total(items):
    """Return the sum in bold."""
    return f"<b>{sum(items)}</b>"
