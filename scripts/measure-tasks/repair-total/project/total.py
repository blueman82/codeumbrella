"""Adds the numbers of a file."""

import sys

total = 0
with open(sys.argv[1]) as lines:
    for line in lines:
        total += int(line.split(",")[1])
print(total)
