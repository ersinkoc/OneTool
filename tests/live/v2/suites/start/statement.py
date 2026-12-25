from money import cents


def read(line):
    name, price = line.split(";")
    return name, cents(price)
