# Held out of the project and the model transcript.
from shop.orders.line import line

mug = {"sku": "a", "price": 700}
assert line(mug, 1)["quantity"] == 1
for wrong in (0, -1):
    try:
        line(mug, wrong)
    except ValueError as error:
        assert str(error) == "quantity must be positive"
    else:
        raise AssertionError(wrong)
