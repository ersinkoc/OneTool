import unittest

from shop.shipping.cost import cost


class ShippingTests(unittest.TestCase):
    def test_cost(self):
        self.assertEqual(cost(3000), 495)
        self.assertEqual(cost(6000), 0)
