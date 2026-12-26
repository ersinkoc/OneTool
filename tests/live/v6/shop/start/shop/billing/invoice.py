"""Invoices."""
from shop.billing.tax import tax


def invoice(value, shipping):
    """Return the amounts of an invoice."""
    net = value + shipping
    return {"net": net, "tax": tax(net), "total": net + tax(net)}
