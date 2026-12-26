"""Products."""
from shop.common.checks import amount


def product(sku, name, price):
    """Return a product record."""
    return {"sku": sku, "name": name, "price": amount(price)}
