# Held out of the project and the model transcript.
from split import split

assert split(1003, 4) == [250, 251, 251, 251]
assert split(2, 5) == [0, 0, 0, 1, 1]
assert split(7, 1) == [7]
