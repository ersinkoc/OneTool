import unittest

from shop.stock.level import available
from shop.stock.reorder import wanted


class StockTests(unittest.TestCase):
    def test_stock(self):
        self.assertEqual(available(5, 7), 0)
        self.assertEqual(wanted(3, 10), 7)
