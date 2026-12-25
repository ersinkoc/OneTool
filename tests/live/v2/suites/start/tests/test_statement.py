import unittest

import statement


class StatementTest(unittest.TestCase):
    def test_row(self):
        self.assertEqual(statement.read("Coffee;12.50"), ("Coffee", 1250))

    def test_decimal_comma_is_rejected(self):
        with self.assertRaises(ValueError):
            statement.read("Coffee;12,50")


if __name__ == "__main__":
    unittest.main()
