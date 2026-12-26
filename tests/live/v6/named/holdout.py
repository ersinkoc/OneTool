# Held out of the project and the model transcript.
from shop.shipping.cost import cost

assert cost(5000) == 0
assert cost(4999) == 495
assert cost(5001) == 0
