import unittest

import stats


class Test(unittest.TestCase):
    def test_median_of_even_length(self):
        self.assertEqual(stats.median([4, 1, 3, 2]), 2.5)


if __name__ == "__main__":
    unittest.main()
