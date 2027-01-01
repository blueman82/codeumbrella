"""The record check: is each line of the factory records on the page of Hollis?

    python3 check_records.py          one line for each fault, and exit code 1 with a fault

It reads the runs of all projects and changes nothing. A fault has the rule, the step and a count, and no text of a task.
A step can stay off the page only with a reason in QUIET or CHOICE. A new step of the factory has no reason yet, so it is a fault."""
import collections
import sys

import facts

# These commands are not on the page while their result is good.
QUIET = {
    'copy': 'preparation', 'copy_tests': 'preparation', 'mark': 'preparation', 'recall': 'preparation: the plan has its result', 'take_master': 'preparation', 'set_version': 'preparation',
    'before_fresh_attack': 'preparation: it only hides the earlier results',
    'test_before': 'a bad result is on the page', 'ste_check': 'a bad result is on the page', 'ste_check_plan': 'a bad result is on the page', 'size_check': 'a bad result is on the page',
    'required_checks': 'a bad result is on the page', 'show_github_checks': 'the question after it has the count of the checks', 'wait_for_joined_checks': 'a bad result is on the page',
    'work_was_done': 'a guard with nothing to tell', 'no_locked_files': 'a guard with nothing to tell', 'check_joined': 'a guard with nothing to tell',
    'check': 'the start of the checkers, and each checker is on the page',
    'attack_plan': 'each attacker is on the page', 'attack_plan_2': 'each attacker is on the page', 'attack_plan_3': 'each attacker is on the page',
    'run_tests': 'the start of the full tests, and check_tests is on the page',
    'look_for_no': 'it picks the next step', 'look_for_stops': 'it picks the next step', 'look_for_lesson': 'it picks the next step', 'look_for_outdated_test': 'it picks the next step',
    'same_master': 'it picks the next step', 'join_master': 'it picks the next step', 'find_pr': 'it picks the next step',
    'push': 'a part of the PR, and the question has its link', 'open_pr': 'a part of the PR, and the question has its link',
    'merge': 'the step Merged has it', 'merge_goal': 'the step Merged has it',
    'save_lessons': 'cleaning after the merge', 'tidy_lessons': 'cleaning after the merge', 'queue_follow_ups': 'cleaning after the merge', 'clean_up': 'cleaning after the merge',
    'queue_tasks': 'the goal page has its tasks', 'open_trial': 'preparation', 'copy_trial': 'the goal page has it', 'open_goal_pr': 'a part of the PR, and the question has its link',
    'check_goal_pr': 'the question after it has the count of the checks', 'clean_goal': 'cleaning after the merge',
}
# A bad result of these commands only picks the next step, and the run goes on. A bad result that stops the run is always on the page.
CHOICE = {
    'attack_plan': 'the bad attacker is on the page', 'attack_plan_2': 'the bad attacker is on the page', 'attack_plan_3': 'the bad attacker is on the page',
    'check': 'the bad checker is on the page', 'run_tests': 'the bad checker is on the page', 'find_pr': 'there is no PR yet', 'same_master': 'the main branch changed', 'join_master': 'the merge with the main branch comes next, and it is on the page',
    'look_for_no': 'it picks the next step', 'look_for_stops': 'it picks the next step', 'look_for_lesson': 'it picks the next step', 'look_for_outdated_test': 'it picks the next step',
    'work_was_done': 'the builder works again, and that is on the page', 'merge': 'the main branch changed, and the factory does the steps before it again',
}


def faults(project, rid, state):
    """The faults of one run, one text for each."""
    log = facts.lines(f"{project['runs']}{rid}/log.jsonl")
    try:
        items = facts.read_run(project, rid, state, facts.Known)['items']
    except Exception as e:
        return [f'a run that Hollis cannot read: {type(e).__name__}']
    out, there = [], {i.get('line') for i in items}
    gates = collections.Counter(i['step'] for i in items if i['kind'] == 'gate')  # a question comes from the events, so it has no line
    for n, x in enumerate(log):
        step = x['step']
        if n in there:
            continue
        if gates[step]:
            gates[step] -= 1
        elif facts.stops(log, n, state):
            out.append(f'a stop that is not on the page: {step}')
        elif step not in (QUIET if x['ok'] else CHOICE):
            out.append(f"a {'good' if x['ok'] else 'bad'} step that is not on the page: {step}")
    merged = state['status'] == 'Done' and any(x['ok'] and x['step'] in facts.MERGED.values() for x in log)
    if merged != any(i['kind'] == 'merge' for i in items):
        out.append('a merge that is not correct on the page')
    if abs(sum(x.get('dollars') or 0 for x in log) - sum(i.get('dollars') or 0 for i in items if i['step'] != 'inspector')) > .01:
        out.append('the cost of the steps is not the cost in the record')
    return out


def check():
    """Each fault of all runs with its count. A run that works changes its files during the check, so it waits for its end."""
    return collections.Counter(f for project, rid, state in facts.every_run(facts.projects()) if state['status'] != 'Running' for f in faults(project, rid, state))


if __name__ == '__main__':
    found = check()
    for fault, n in sorted(found.items()):
        print(f'{fault} ({n} times)' if n > 1 else fault)
    sys.exit(bool(found))
