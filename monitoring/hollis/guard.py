"""Runs before each tool of the AI that speaks with the person. `turn.json` says who spoke, and what the window allowed. An error is a no."""
import json, os, re, sys


STARTS = r'\.codeumbrella/+(queue|goals|graph|auto-start)'


def judge(turn, tool, given):
    """Gives the reason of a no, or an empty text. Then the permissions and the hooks of the person come next."""
    if not turn['person']:
        return 'The person did not ask for this. Answer with the facts that you have.'
    text = re.sub(r'[\\\'"]', '', str(given.get('command', '')))
    if re.search(r'codeumbrella\s+([^\s;&|]+\s+)*?(answer|run|goal|stop|resume|requeue|clean|auto-start)\b', text):
        return 'Use DO for the factory. The person agrees on the card.'
    # A file in the queue can start by itself. So a change there is a start, and also a change of what holds the starts.
    path = os.path.realpath(str(given.get('file_path') or given.get('notebook_path') or ''))
    if tool == 'Bash' and re.search(r'queue_names|' + STARTS, text) or tool in ('Write', 'Edit', 'MultiEdit', 'NotebookEdit') and re.search(STARTS, path, re.I):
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
        no = judge(turn, call['tool_name'], call['tool_input'])
        if not no and turn.get('only'):
            os.rename(file, file + '.used')  # one yes is for one time: the next tool finds no file, and that is a no
    except FileNotFoundError:
        no = 'The yes of the person was for one time, and it is used up.'
    except Exception as e:
        no = 'The guard of Hollis has an error: ' + repr(e)
    if no:
        print(json.dumps(dict(hookSpecificOutput=dict(hookEventName='PreToolUse', permissionDecision='deny', permissionDecisionReason=no))))
