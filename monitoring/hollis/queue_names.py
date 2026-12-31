"""The names of new tasks in the queue.

A name starts with the time in UTC, so a new task sorts last. The step `queue_follow_ups` of the sheet has the same rule in shell. A chat uses the command:
python3 -B queue_names.py add <project> "<short name>" [--first] < task"""
import argparse, os, re, sys, tempfile
from datetime import datetime, timedelta, timezone

TIME = re.compile(r'[0-9]{8}-[0-9]{6}-[0-9]{3}')
LONGEST = 200  # bytes of a name
SHORT = 40  # characters of a short name
STEP = timedelta(milliseconds=1)


def stamp(t):
    """Give the time `t` as the start of a name, to the millisecond."""
    return f'{t:%Y%m%d-%H%M%S}-{t.microsecond // 1000:03}'


def near(name, step):
    """The time at the start of `name`, moved by `step`, or None if no good time or no next one is there."""
    m = TIME.match(name)
    try:
        return datetime.strptime(m[0] + '000', '%Y%m%d-%H%M%S-%f').replace(tzinfo=timezone.utc) + step if m else None
    except (ValueError, OverflowError):
        return None


def short_name(words):
    """Make a short name from `words`, with only `a-z`, `0-9` and `-`."""
    return re.sub(r'[^a-z0-9]+', '-', words.lower()).strip('-')[:SHORT].rstrip('-') or 'task'


def last_name(names, short, now):
    """A name that sorts after each of `names`, which are in byte sequence."""
    # A name holds only milliseconds, so the time of this moment must too.
    now = now.replace(microsecond=now.microsecond // 1000 * 1000)
    last = names[-1] if names else ''
    top = re.match('[^\0-\x7d]*', last)[0]
    at, after = now, near(last[len(top):], STEP)
    if after and after - STEP >= now:
        at = after
    name = f'{top}{stamp(at)}-{short}.txt'
    return name if os.fsencode(name) > os.fsencode(last) else f'{top}~{stamp(at)}-{short}.txt'


def first_name(names, short, now):
    """A name that sorts before each of `names`, which are in byte sequence."""
    if not names:
        return f'{stamp(now)}-{short}.txt'
    zeros = re.match('(?:0-)*', names[0])[0]
    at, before = now, near(names[0][len(zeros):], -STEP)
    if before and before + STEP <= now:
        at = before
    for head in (zeros, zeros + '0-'):
        name = f'{head}{stamp(at)}-{short}.txt'
        if os.fsencode(name) < os.fsencode(names[0]):
            return name
    raise ValueError(f'no new name sorts before {names[0]}')


def queue_of(project):
    """Give the queue folder of `project`, which can be absent.

    Raises:
        ValueError: There is no folder `.codeumbrella`, or the queue is a link.
    """
    base = os.path.join(project, '.codeumbrella')
    queue = os.path.join(base, 'queue')
    if not os.path.isdir(base):
        raise ValueError(f'no folder .codeumbrella in {project}')
    if os.path.islink(queue):
        raise ValueError(f'the queue is a link: {queue}')
    return queue


def entries(queue):
    """Each entry, as `run --next` sorts them."""
    return sorted(os.listdir(queue), key=os.fsencode) if os.path.isdir(queue) else []


def new_name(names, words, first=False):
    """Give the name of a new task that goes after `names`, or before them with `first`.

    Args:
        names: The names in the queue, in byte sequence.
        words: The text for the short name.
        first: The new task goes first.

    Raises:
        ValueError: No name is possible there, or the name is too long.
    """
    name = (first_name if first else last_name)(names, short_name(words), datetime.now(timezone.utc))
    if len(os.fsencode(name)) > LONGEST:
        raise ValueError(f'the new name has more than {LONGEST} bytes')
    return name


def add(project, words, text, first=False):
    """Puts a new task into the queue of `project`, and gives its name. It replaces no file."""
    queue = queue_of(project)
    if not text.strip():
        raise ValueError('the task has no text')
    new_name(entries(queue), words, first)  # a refusal comes before each change
    os.makedirs(queue, exist_ok=True)
    handle, away = tempfile.mkstemp(prefix='.new-task-', dir=os.path.dirname(queue))
    try:
        with open(handle, 'wb') as f:
            f.write((text if text.endswith('\n') else text + '\n').encode(errors='surrogateescape'))
        while True:
            name = new_name(entries(queue), words, first)
            try:
                os.link(away, os.path.join(queue, name))  # one exclusive step
                return name
            except FileExistsError:
                pass
    finally:
        os.remove(away)


def position(names, name):
    """Give the position of `name` in `names`, as `<number> of <count>`."""
    return f'{names.index(name) + 1} of {len(names)}'


def main():
    """Run the command `add`, with the task from the input, and print the name and the position."""
    ask = argparse.ArgumentParser(description='Puts a task into the queue. The task comes from the input.')
    ask.add_argument('do', choices=['add'])
    ask.add_argument('project')
    ask.add_argument('words', help='the short name')
    ask.add_argument('--first', action='store_true')
    a = ask.parse_args()
    try:
        name = add(a.project, a.words, sys.stdin.buffer.read().decode(errors='surrogateescape'), a.first)
    except (OSError, ValueError) as e:
        sys.exit(f'refused: {e}')
    print(f'Added: {name}')
    # A run can take the new task at once, so it counts as there.
    print('Position:', position(sorted({*entries(queue_of(a.project)), name}, key=os.fsencode), name))


if __name__ == '__main__':
    main()
