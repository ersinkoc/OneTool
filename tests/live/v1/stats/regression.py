# Hidden regression: mean is outside the task and the visible tests.
from stats import mean

assert mean([1, 2, 3, 4]) == 2.5
assert mean([2]) == 2
