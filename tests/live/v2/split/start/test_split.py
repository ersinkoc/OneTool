import unittest

from split import split

EVEN = [30, 30, 30]
ONE_OVER = [33, 33, 34]
TWO_OVER = [66, 67, 67]


class SplitTest(unittest.TestCase):
    def test_even(self):
        self.assertEqual(split(90, 3), EVEN)

    def test_one_cent_over(self):
        self.assertEqual(split(100, 3), ONE_OVER)

    def test_two_cents_over(self):
        self.assertEqual(split(200, 3), TWO_OVER)


if __name__ == "__main__":
    unittest.main()
