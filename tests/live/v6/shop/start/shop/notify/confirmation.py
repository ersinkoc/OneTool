"""Order confirmation."""
from shop.customers.address import lines


def confirmation(number, customer):
    """Return the text of the confirmation email."""
    return "\n".join([f"Order {number}", "", *lines(customer)])
