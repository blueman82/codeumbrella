"""A simulated `claude` or `codex` for `builder_hook.rs`. No AI, no network.

Use: worker.py <claude|codex> <folder> <the arguments of the tool>

It does the items of `<folder>/plan.json`, writes a `trace` as the tool does,
and runs the hooks that its arguments give. `<folder>/seen.jsonl` gets one
line for each hook that ran and one line for each end.
"""

import json
import os
import re
import shlex
import subprocess
import sys
import time

TOOL, TOP, ARGS = sys.argv[1], sys.argv[2], sys.argv[3:]
SUMMARY = "I am done."

# The number fields in the last line of Claude. The supervisor reads them, and
# `scripts/compare-claude` compares them with the actual Claude.
NUMBERS = {
    "total_cost_usd": 0.01,
    "num_turns": 1,
    "modelUsage": {"simulated-model": {}},
    "usage": {
        "input_tokens": 1,
        "cache_creation_input_tokens": 1,
        "cache_read_input_tokens": 1,
        "output_tokens": 1,
    },
}


def emit(line):
    """Writes one line of the `trace`."""
    print(json.dumps(line), flush=True)


def log(line):
    """Writes one line for the test."""
    with open(os.path.join(TOP, "seen.jsonl"), "a", encoding="utf-8") as file:
        file.write(json.dumps(line) + "\n")


class Toml:
    """Reads one inline TOML value: a text, a number, a list or a table."""

    def __init__(self, text):
        self.text, self.at = text, 0

    def skip(self):
        while self.at < len(self.text) and self.text[self.at] in " \t\n,":
            self.at += 1

    def take(self, pattern):
        self.skip()
        found = re.compile(pattern).match(self.text, self.at)
        if found is None:
            raise ValueError("bad TOML: " + self.text[self.at :])
        self.at = found.end()
        return found.group(0)

    def peek(self):
        self.skip()
        return self.text[self.at : self.at + 1]

    def value(self):
        mark = self.peek()
        if mark == '"':
            return json.loads(self.take(r'"(\\.|[^"\\])*"'))
        if mark == "'":
            return self.take(r"'[^']*'")[1:-1]
        if mark == "[":
            return self.items()
        if mark == "{":
            return self.table()
        return json.loads(self.take(r"true|false|[0-9]+"))

    def items(self):
        self.take(r"\[")
        found = []
        while self.peek() != "]":
            found.append(self.value())
        self.take(r"\]")
        return found

    def table(self):
        self.take(r"\{")
        found = {}
        while self.peek() != "}":
            key = self.take(r'"[^"]*"|[A-Za-z0-9_-]+').strip('"')
            self.take("=")
            found[key] = self.value()
        self.take(r"\}")
        return found


def claude_hooks():
    """The hooks in the text of `--settings`."""
    settings = json.loads(ARGS[ARGS.index("--settings") + 1])
    if settings.get("disableAllHooks"):
        return {}
    return settings.get("hooks", {})


def codex_hooks():
    """The hooks in the options `-c hooks.<event>=<list>`."""
    found = {}
    for flag, text in zip(ARGS, ARGS[1:]):
        if flag == "-c" and text.startswith("hooks."):
            name, value = text.split("=", 1)
            found[name.split(".", 1)[1].strip()] = Toml(value).value()
    return found


with open(os.path.join(TOP, "plan.json"), encoding="utf-8") as plan_file:
    PLAN = json.load(plan_file)


def starts():
    """The count of the tries before this one."""
    path = os.path.join(TOP, "seen.jsonl")
    if not os.path.exists(path):
        return 0
    with open(path, encoding="utf-8") as file:
        return sum(json.loads(line)["event"] == "start" for line in file)


def untested():
    """The field `untested` of the notebook at the start of the worker."""
    with open(os.path.join("..", "state.json"), encoding="utf-8") as file:
        return json.load(file).get("untested", False)


STARTS = starts()
log({"event": "start", "args": ARGS, "untested": untested()})
HOOKS = claude_hooks() if TOOL == "claude" else codex_hooks()


def hook(event, tool, fields):
    """Runs each hook of the event, and gives their outputs."""
    if PLAN.get("no_hooks"):
        return []
    given = {"session_id": "s", "transcript_path": "/dev/null", "cwd": os.getcwd()}
    given.update({"hook_event_name": event}, **fields)
    if tool:
        given["tool_name"] = tool
    env = dict(os.environ)
    if PLAN.get("no_env"):
        env = {k: v for k, v in env.items() if "CODEUMBRELLA" not in k}
    outputs = []
    for group in HOOKS.get(event, []):
        matcher = group.get("matcher", "")
        if tool and matcher not in ("", "*") and not re.fullmatch(matcher, tool):
            continue
        for entry in group["hooks"]:
            text = PLAN.get("input", json.dumps(given))
            code, out, seconds = start(entry, text, env)
            line = {"event": event, "code": code, "out": out, "seconds": seconds}
            log({**line, "timeout": entry["timeout"]})
            outputs.append(json.loads(out) if out.strip() else {})
    return outputs


def start(entry, text, env):
    """Runs one hook command, and gives its exit code, output and time."""
    begin = time.monotonic()
    pipe = subprocess.PIPE
    command = ["sh", "-c", entry["command"]]
    child = subprocess.Popen(command, stdin=pipe, stdout=pipe, env=env, text=True)
    if PLAN.get("open_input"):
        # The input stays open, and the hook gets no text.
        child.wait(timeout=entry["timeout"])
        out = child.stdout.read()
    else:
        out, _ = child.communicate(text, timeout=entry["timeout"])
    return child.returncode, out, time.monotonic() - begin


def shell(item):
    """Does the actual work of a command, such as a change of a file."""
    if "do" in item:
        subprocess.run(["sh", "-c", item["do"]], check=True)


def write(item):
    """Does an edit."""
    if not item.get("bad"):
        with open(item["edit"], "a", encoding="utf-8") as file:
            file.write(item.get("text", "new\n"))


def claude_item(n, item):
    """One command or one edit of Claude."""
    use = f"toolu_{n}"
    if "run" in item:
        name, given = "Bash", {"command": item["run"]}
        if item.get("timeout"):
            given["timeout"] = item["timeout"]
    else:
        name, given = "Edit",{"file_path": os.path.abspath(item["edit"])}
    call = {"type": "tool_use", "id": use, "name": name, "input": given}
    emit({"type": "assistant", "message": {"content": [call]}})
    fields = {"tool_input": given, "tool_use_id": use}
    hook("PreToolUse", name, fields)
    if "run" in item:
        shell(item)
        code, out = item.get("exit", 0), item.get("out", "")
        error = f"Exit code {code}\n{out}".strip()
    else:
        write(item)
        code, out = int(item.get("bad", False)), "edited"
        error = item.get("out", "String to replace not found in file.")
    if code is None:
        # The tool stopped the command at the time limit. The records of
        # actual runs have this form, with the output after the two lines.
        code = 143
        error = f"Exit code 143\nCommand timed out after {item['after']}\n{out}".strip()
    if "raw" in item:
        # An error with this text and no exit code.
        code, error = 1, item["raw"]
    if code:
        more = {"error": error, "is_interrupt": False}
        hook("PostToolUseFailure", name, {**fields, **more})
        text, result = error, "Error: " + error
    else:
        result = {"stdout": out, "stderr": "", "interrupted": False}
        if "hidden" in item:
            # Claude found a failure behind a pipe.
            result["hiddenRunFailure"] = item["hidden"]
        hook("PostToolUse", name, {**fields, "tool_response": result})
        text = out
    back = {"type": "tool_result", "tool_use_id": use, "content": text}
    back["is_error"] = bool(code)
    message = {"content": [back]}
    emit({"type": "user", "message": message, "tool_use_result": result})


def codex_item(n, item):
    """One command or one edit of Codex."""
    done = {"id": f"item_{n}"}
    if "run" in item:
        shell(item)
        code, text = item.get("exit", 0), item.get("out", "")
        name, given = "Bash", {"command": item["run"]}
        done.update(type="command_execution", aggregated_output=text)
        outer = "/bin/zsh -lc " + shlex.quote(item["run"])
        done.update(command=outer, exit_code=code)
        done["status"] = "failed" if code else "completed"
    else:
        write(item)
        name, given = "apply_patch", {"command": "*** Begin Patch"}
        change = {"path": os.path.abspath(item["edit"]), "kind": "update"}
        done.update(type="file_change", changes=[change], status="completed")
        code, text = 0, "Success."
        if item.get("bad"):
            done["status"] = "failed"
    if PLAN.get("late_trace"):
        text = f"Exit code: {code}\nOutput:\n{text}"
    line = {"type": "item.completed", "item": done}
    if not PLAN.get("late_trace"):
        emit(line)
    fields = {"tool_input": given, "tool_use_id": f"call_{n}"}
    hook("PostToolUse", name, {**fields, "tool_response": text})
    if PLAN.get("late_trace"):
        emit(line)


def claude_end(n, said):
    """Gives the result. It gives back the text of a refusal."""
    use = f"toolu_{n}"
    call = {"type": "tool_use", "id": use, "name": "StructuredOutput", "input": said}
    emit({"type": "assistant", "message": {"content": [call]}})
    fields = {"tool_input": said, "tool_use_id": use}
    for output in hook("PreToolUse", "StructuredOutput", fields):
        special = output.get("hookSpecificOutput", {})
        if special.get("permissionDecision") == "deny":
            reason = special["permissionDecisionReason"]
            back = {"type": "tool_result", "tool_use_id": use, "content": reason}
            back["is_error"] = True
            emit({"type": "user", "message": {"content": [back]}})
            return reason
    result = {"type": "result", "is_error": False, "result": ""}
    emit({**result, "structured_output": said, **NUMBERS})
    return None


def codex_end(n, said):
    """Gives the result. It gives back the text of a refusal."""
    text = json.dumps(said)
    item = {"id": f"item_{n}", "type": "agent_message", "text": text}
    emit({"type": "item.completed", "item": item})
    fields = {"last_assistant_message": text, "stop_hook_active": n > 1}
    for output in hook("Stop", "", fields):
        if output.get("decision") == "block":
            return output["reason"]
    with open(ARGS[ARGS.index("--output-last-message") + 1], "w", encoding="utf-8") as file:
        file.write(text)
    return None


def main():
    """Does the plan. After a refusal, it goes on with the next item."""
    sys.stdin.read()
    # Each try has its own items. A later try gets the last ones.
    tries = PLAN.get("tries") or [PLAN["items"]]
    items = list(tries[min(STARTS, len(tries) - 1)])
    # A worker that does not obey says good again and again.
    items += [{"end": True}] * 10
    for n, item in enumerate(items):
        if "break" in item:
            sys.exit(3)
        if "end" not in item:
            (claude_item if TOOL == "claude" else codex_item)(n, item)
            continue
        said = {"ok": item["end"], "summary": SUMMARY}
        reason = (claude_end if TOOL == "claude" else codex_end)(n, said)
        log({"event": "end", "refused": reason})
        if reason is None:
            return


main()
