import unittest

from shop.billing.invoice import invoice
from shop.billing.discount import percent


class BillingTests(unittest.TestCase):
    def test_invoice(self):
        self.assertEqual(invoice(1000, 495), {"net": 1495, "tax": 314, "total": 1809})

    def test_discount(self):
        self.assertEqual(percent(999, 10), 900)
