"""Counts the words of a file, or shows the most frequent words."""

import argparse
from collections import Counter

parser = argparse.ArgumentParser()
parser.add_argument("--top", type=int)
parser.add_argument("file")
args = parser.parse_args()
with open(args.file) as file:
    words = file.read().split()
if args.top is None:
    print(len(words))
else:
    pairs = sorted(Counter(words).items(), key=lambda pair: (-pair[1], pair[0]))
    for word, count in pairs[: args.top]:
        print(word, count)
