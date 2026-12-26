import unittest

from shop.customers.customer import customer
from shop.notify.confirmation import confirmation


class NotifyTests(unittest.TestCase):
    def test_confirmation(self):
        row = customer("Ann Lee", "Dam 1", "1012", "Amsterdam")
        self.assertEqual(confirmation("7", row), "Order 7\n\nAnn Lee\nDam 1\n1012 Amsterdam")
