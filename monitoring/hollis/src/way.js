// Where a task is on its way: 0 is the start, Q1 and Q2 are the two questions at the ball, and 1 is the merge.
export const Q1 = .34, Q2 = .84;
// The usual sequence of the steps, before, between and after the two questions. A goal has its own steps.
const PARTS = [
  ['copy copy_goal', 'test_before', 'recall', 'plan propose_tasks', 'attack_plan attack_risks attack_tests check_attack', 'correct_plan sequence_tasks', 'attack_plan_2 attack_risks_2 attack_tests_2 check_attack_2', 'correct_plan_2', 'attack_plan_3 attack_risks_3 attack_tests_3 check_attack_3', 'correct_plan_3', 'attack_plan_4', 'before_fresh_attack fresh_attack check_fresh_attack', 'correct_plan_4', 'attack_plan_5', 'ste_check_plan correct_words required_checks'],
  ['mark copy_tests queue_tasks open_trial', 'build do_tasks', 'look_for_no check_no simplify', 'do_work work_was_done take_master fix_merge', 'learn look_for_stops check_lessons correct_lessons', 'set_version check_limit write_pr', 'size_check ste_check supervisor_check', 'look_for_outdated_test copy_trial', 'check run_tests check_tests check_safety check_review check_security check_use test_goal try_goal', 'repair', 'look_for_lesson correct_lesson no_locked_files push', 'follow_up check_follow_ups correct_follow_ups', 'find_pr open_pr open_goal_pr show_github_checks check_goal_pr show_goal'],
  ['same_master join_master check_joined wait_for_joined_checks', 'merge merge_goal', 'wait_for_merge wait_for_goal', 'save_lessons tidy_lessons queue_follow_ups', 'clean_up clean_goal'],
];
const FROM = [.06, Q1 + .03, Q2 + .02], TO = [Q1 - .03, Q2 - .03, .97], AT = { look_at_tests: Q1, look_at_tasks: Q1, approval: Q2, approve_goal: Q2 }, SPOT = {};
PARTS.forEach((l, n) => l.forEach((s, k) => s.split(' ').forEach(x => { SPOT[x] = [FROM[n] + (TO[n] - FROM[n]) * k / l.length, (TO[n] - FROM[n]) / l.length]; })));
const spot = s => { for (; s; s = s.replace(/_?\d+$/, '')) { if (SPOT[s] || AT[s]) return SPOT[s] || [AT[s], 0]; if (!/\d$/.test(s)) return; } };
export const known = s => !!spot(s);

// `usual(i)` gives the usual seconds of a step. The light goes on inside a step, but it does not get to the next one before the task does.
export function way(r, now, usual = () => 0) {
  const l = r.items.filter(i => i.kind !== 'wait' && i.step !== 'inspector'), n = l.findLastIndex(i => !i.end), i = l[n] || l.at(-1); if (!i) return FROM[0];
  if (['gate', 'chat'].includes(i.kind)) { const q = AT[i.step] || (l.some(x => x.kind === 'gate' && x !== i) ? Q2 : Q1); return !i.end ? q : i.bad ? q - .02 : q + .02; }
  const k = l.findLastIndex((x, k) => k <= l.indexOf(i) && known(x.step)), s = k < 0 ? [FROM[0], 0] : spot(l[k].step); // a step with no name here stays at the last known one
  return s[0] + s[1] * (i.end ? .95 : .9 * (1 - Math.exp(-Math.max(0, now - i.start) / 1000 / (usual(i) || 300))));
}
