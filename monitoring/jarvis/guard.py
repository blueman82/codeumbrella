"""Runs before each tool of the AI that speaks with the person. `turn.json` says who spoke, and what the window allowed. An error is a no."""
import json, os, re, sys


def judge(turn, tool, given):
    """Gives the reason of a no, or an empty text. Then the permissions and the hooks of the person come next."""
    if not turn['person']:
        return 'The person did not ask for this. Answer with the facts that you have.'
    if re.search(r'codeumbrella[\'"]?\s+([^\s;&|]+\s+)*?(answer|run|stop|resume|requeue)\b', str(given.get('command', ''))):
        return 'Use DO for the factory. The person agrees on the card.'
    only = turn.get('only')
    exact = lambda t, g: [t, {k: v for k, v in g.items() if k != 'description'}]
    if only and exact(tool, given) != exact(*only):
        return 'The person allowed only the exact text of the window. This is a different text. Stop, and tell the person.'
    return ''


if __name__ == '__main__':
    try:
        call, file = json.load(sys.stdin), sys.argv[1]
        no = judge(json.load(open(file)), call['tool_name'], call['tool_input'])
    except Exception as e:
        no = 'The guard of Jarvis has an error: ' + repr(e)
    if no:
        print(json.dumps(dict(hookSpecificOutput=dict(hookEventName='PreToolUse', permissionDecision='deny', permissionDecisionReason=no))))
