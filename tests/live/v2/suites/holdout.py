# Held out of the project and the model transcript.
from cart import total
from money import cents

assert total(["1,234,567.89", "0.11"]) == 123456800
assert cents("12,345") == 1234500
assert cents("999.99") == 99999
