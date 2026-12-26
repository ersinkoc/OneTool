import unittest

from shop.orders.line import line
from shop.orders.order import goods


class OrdersTests(unittest.TestCase):
    def test_goods(self):
        mug = {"sku": "a", "price": 700}
        self.assertEqual(goods([line(mug, 2), line(mug, 3)]), 3500)

    def test_negative(self):
        with self.assertRaises(ValueError):
            line({"sku": "a", "price": 700}, -1)
