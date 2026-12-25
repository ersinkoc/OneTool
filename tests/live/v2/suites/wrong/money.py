def cents(text):
    """Cents in a price such as 12 or 12.50."""
    whole, dot, part = text.replace(",", "").partition(".")
    if not whole.isdecimal() or dot and not (part.isdecimal() and len(part) == 2):
        raise ValueError(f"not a price: {text}")
    return int(whole) * 100 + int(part or 0)
