import sys

with open(sys.argv[1]) as file:
    words = file.read().split()
print(len(words))
