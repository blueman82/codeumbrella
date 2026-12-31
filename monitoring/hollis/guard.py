"""Runs before each tool of the AI that speaks with the person. `turn.json` says who spoke, and what the window allowed. An error is a no."""
import json, os, re, sys


HOME = re.compile(r'\.codeumbrella\b(?!/+lessons\.md$)|queue_names', re.I)
READS = r'\s*(?:ls|cat|grep|head|tail|wc|jq)\b[^;&|<>`$()\\\n]*'
QUOTED = r'''\'[^'\n]*\'|"[^"$`\\\n]*"'''  # a text in which the shell changes nothing


def judge(turn, tool, given, cwd=''):
    """Gives the reason of a no, or an empty text. Then the permissions and the hooks of the person come next."""
    if not turn['person']:
        return 'The person did not ask for this. Answer with the facts that you have.'
    text = re.sub(r'[\\\'"]', '', str(given.get('command', '')))
    if re.search(r'codeumbrella\s+([^\s;&|]+\s+)*?(answer|run|goal|stop|resume|requeue|clean|auto-start)\b', text, re.I):
        return 'Use DO for the factory. The person agrees on the card.'
    # A file in the queue can start by itself. So a change there is a start, and also a change of the sheet or of what holds the starts.
    # The words of a shell command can hide a path. The permissions of the person are the wall behind this one.
    path = str(given.get('file_path') or given.get('notebook_path') or '')
    simple = re.sub(QUOTED, 'x', str(given.get('command', ''))).replace('2>/dev/null', '')
    reads = re.fullmatch(rf'(?:cd [^;&|<>`$()\\\n]*&&)?{READS}(?:\|{READS})*', simple)
    if tool == 'Bash' and HOME.search(f'{cwd} {text}') and not reads or tool in ('Write', 'Edit', 'MultiEdit', 'NotebookEdit') and any(map(HOME.search, (path, os.path.realpath(path)))):  # `.codeumbrella` can be a link
        return 'Use DO for the queue. The person agrees on the card. To read a file there, use the tool Read.'
    only = turn.get('only')
    exact = lambda t, g: [t, {k: v for k, v in g.items() if t != 'Bash' or k != 'description'}]  # the AI writes a new description each time
    if only and exact(tool, given) != exact(*only):
        return 'The person allowed only the exact text of the window. This is a different text. Stop, and tell the person.'
    return ''


if __name__ == '__main__':
    try:
        call, file = json.load(sys.stdin), sys.argv[1]
        turn = json.load(open(file))
        no = judge(turn, call['tool_name'], call['tool_input'], str(call.get('cwd', '')))
        if not no and turn.get('only'):
            os.rename(file, file + '.used')  # one yes is for one time: the next tool finds no file, and that is a no
    except FileNotFoundError:
        no = 'The yes of the person was for one time, and it is used up.'
    except Exception as e:
        no = 'The guard of Hollis has an error: ' + repr(e)
    if no:
        print(json.dumps(dict(hookSpecificOutput=dict(hookEventName='PreToolUse', permissionDecision='deny', permissionDecisionReason=no))))
