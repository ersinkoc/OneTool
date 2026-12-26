import unittest

import core


class TotalTests(unittest.TestCase):
    def test_core_total(self):
        self.assertEqual(core.total([2, 3]), 5)
        self.assertEqual(core.total([]), 0)


if __name__ == "__main__":
    unittest.main()
