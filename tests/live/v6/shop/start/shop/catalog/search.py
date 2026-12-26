"""Product search."""
from shop.common.text import tidy


def find(products, words):
    """Return products whose name holds the words."""
    return [item for item in products if tidy(words) in tidy(item["name"])]
