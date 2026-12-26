# Held out of the project and the model transcript.
from shop.common.text import tidy
from shop.customers.customer import customer
from shop.notify.confirmation import confirmation

for code in ("1012 ab", "1012 AB"):
    text = confirmation("7", customer("Ann Lee", "Dam 1", code, "Amsterdam"))
    assert text == "Order 7\n\nAnn Lee\nDam 1\n1012 AB Amsterdam", text
assert tidy(" Blue  Mug") == "blue mug"
