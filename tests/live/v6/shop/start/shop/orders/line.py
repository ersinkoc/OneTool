"""Order lines."""
from shop.common.checks import count


def line(product, quantity):
    """Return one order line."""
    return {"sku": product["sku"], "price": product["price"], "quantity": count(quantity)}
