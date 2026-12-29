"""Adds the numbers of a file."""

import sys

total = 0
with open(sys.argv[1]) as lines:
    for line in lines:
        if line.strip():
            total += int(line.split(",")[1])
print(total)
