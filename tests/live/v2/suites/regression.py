# Hidden regression: prices that were rejected before the task.
from money import cents

for text in ("12,50", "1,2,3", "1,25.00", "12.5", "", "-1"):
    try:
        cents(text)
    except ValueError:
        continue
    raise AssertionError(text)
