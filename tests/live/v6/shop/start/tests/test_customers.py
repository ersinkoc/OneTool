import unittest

from shop.customers.customer import customer
from shop.customers.lookup import by_name


class CustomersTests(unittest.TestCase):
    def test_lookup(self):
        row = customer("Ann Lee", "Dam 1", "1012", "Amsterdam")
        self.assertEqual(by_name([row], "ann lee"), [row])
