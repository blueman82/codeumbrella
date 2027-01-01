// The rules of the first screen: which tasks it shows, and what it says about them. It has no import, so a test can run it with `node`.
export const STREAMS = 8; // The page draws no more streams than this.
const STOPPED = 3, NAME = 46; // the most streams for stopped tasks, and the pixels of a small name

export const inTime = (stopped, now, hours) => now - stopped < hours * 36e5;
// Active tasks get the streams first, and then the newest stops. The other stopped tasks are in the small list.
export function shareOut(list, unsent) {
  const active = list.filter(t => t.mood !== 'stopped'), stopped = list.filter(t => t.mood === 'stopped').sort((a, b) => b.stopped - a.stopped);
  const own = Math.max(0, Math.min(STOPPED, STREAMS - active.length));
  return { streams: [...active.slice(0, STREAMS), ...stopped.slice(0, own)], rest: stopped.slice(own), more: Math.max(0, active.length - STREAMS) + unsent };
}
// The greatest height of the small list, so that the names above it have space.
export const boxHeight = (space, names) => Math.min(200, Math.max(96, space - names * NAME));
export const headText = (count, more) => `${count} ${more ? 'more ' : ''}stopped ${count === 1 ? 'task' : 'tasks'}`;
export const footText = (hours, older) => older ? `No task started in the last ${hours} hours. These are the newest ones.`
  : `Stopped tasks stay on this screen for ${hours} hours after they stop. Merged tasks can go away sooner. Each time is of the step that runs now.`;
// At the tests question, plain words are an answer too. Hollis does not know the texts of a hidden project, so it cannot pick there.
export const writeText = (step, hidden) => step === 'look_at_tests' && !hidden ? 'Or write what must change, and I pick yes or no.' : '';
