import unittest, calc
class Test(unittest.TestCase):
 def test_sum(self): self.assertEqual(calc.add(3, 4), 7)
