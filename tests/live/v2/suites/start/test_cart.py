import unittest

import cart


class CartTest(unittest.TestCase):
    def test_total(self):
        self.assertEqual(cart.total(["12.50", "3"]), 1550)

    def test_thousands_separator(self):
        self.assertEqual(cart.total(["1,250.00", "3"]), 125300)


if __name__ == "__main__":
    unittest.main()
