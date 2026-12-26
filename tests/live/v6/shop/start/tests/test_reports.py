import unittest

from shop.reports.sales import per_day


class ReportsTests(unittest.TestCase):
    def test_per_day(self):
        rows = [{"date": "d1", "value": 5}, {"date": "d1", "value": 6}]
        self.assertEqual(per_day(rows), {"d1": 11})
