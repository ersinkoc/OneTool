import unittest

import core
from web import page


class TotalTests(unittest.TestCase):
    def test_core_total(self):
        self.assertEqual(core.total([2, 3]), 5)
        self.assertEqual(core.total([]), 0)

    def test_page_total(self):
        self.assertEqual(page.total([2, 3]), "<b>5</b>")
        self.assertEqual(page.total([]), "<b>0</b>")


if __name__ == "__main__":
    unittest.main()
