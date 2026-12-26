import unittest

from shop.catalog.product import product
from shop.catalog.search import find


class CatalogTests(unittest.TestCase):
    def test_find(self):
        items = [product("a", "Blue Mug", 700), product("b", "Red Mug", 650)]
        self.assertEqual(find(items, " blue  mug"), items[:1])
