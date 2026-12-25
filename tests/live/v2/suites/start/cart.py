from money import cents


def total(prices):
    return sum(cents(price) for price in prices)
