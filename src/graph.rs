//! The instruction sheet: the steps of the factory and the rules between them.

use crate::claude::INIT;
use anyhow::{Context, Result, bail, ensure};
use serde::{Deserialize, de::IgnoredAny};
use std::{collections::BTreeMap, fs, path::Path, path::PathBuf};

/// The first line of an error about lines that the sheet must get or change.
const CHANGES: &str = "the sheet needs these changes:";

/// Who does a step.
#[derive(Debug, Clone, Copy, Default, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    /// A worker does the step.
    #[default]
    Worker,
    /// A person does the step: the supervisor stops and waits for an answer.
    Person,
    /// The supervisor runs the set commands of the step.
    Command,
    /// The supervisor does the steps in the `fan` line at the same time.
    Fan,
    /// The supervisor does the task runs of a goal.
    Runs,
}

/// The provider that does a worker step.
#[derive(Debug, Clone, Copy, Deserialize, PartialEq, Eq, PartialOrd, Ord)]
#[serde(rename_all = "snake_case")]
pub enum Provider {
    /// The `claude` command.
    Claude,
    /// The `codex` command.
    Codex,
}

/// One step of the work.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(deny_unknown_fields, default)]
#[allow(clippy::struct_excessive_bools)] // Each one is a line of the sheet.
pub struct Step {
    /// The role of the worker. Its rules page is `roles/<role>.md`.
    pub role: Option<String>,
    /// Who does the step.
    #[serde(rename = "type")]
    pub kind: Kind,
    /// The commands of a command step. Each command is a list of words.
    pub run: Vec<Vec<String>>,
    /// The commands of a person or worker step. If all are good, no question
    /// comes, or no worker starts.
    pub skip_if: Vec<Vec<String>>,
    /// The steps of a person step that get a try count of 0 after a yes.
    pub reset_tries: Vec<String>,
    /// The steps of a fan step. They run at the same time.
    pub fan: Vec<String>,
    /// The papers that the step reads.
    pub reads: Vec<String>,
    /// The papers that the step writes.
    pub writes: Vec<String>,
    /// The step after a good result. Without it, the run ends here.
    pub next: Option<String>,
    /// The step after a bad result. Without it, a bad result stops the run.
    pub on_bad: Option<String>,
    /// Only this command exit status goes to `on_bad`.
    pub on_bad_exit: Option<u8>,
    /// The maximum number of times that the run can do this step.
    pub max_tries: Option<u32>,
    /// The commands that tell the number of a try and a text for the worker.
    pub history: Vec<Vec<String>>,
    /// For each provider, the model of the worker at a try above 1.
    pub again_model: BTreeMap<Provider, String>,
    /// The provider of a worker step.
    pub provider: Option<Provider>,
    /// The line `tool:` of an earlier sheet. The check refuses it.
    tool: Option<IgnoredAny>,
    /// The model of the provider.
    pub model: Option<String>,
    /// How much the AI thinks. The provider knows the values.
    pub effort: Option<String>,
    /// `true`: the supervisor compares a good result of the worker with the
    /// exit codes of its marked test commands. Only for a worker step.
    pub exit_codes: bool,
    /// `true`: a good result also needs a good run of each whole part of the
    /// test command, as `.codeumbrella/test-cover` tells. Needs `exit_codes`.
    pub full_tests: bool,
    /// Only for a fan step. If only these papers changed after its last bad
    /// result, the good results of the parts that do not read them stay.
    pub keep_if_only: Vec<String>,
    /// `true`: an error of the worker is a bad result, and the run goes to
    /// `on_bad`. Only for a worker step with `on_bad`.
    pub error_is_bad: bool,
    /// `true`: only one such step works at a time, in all projects of the
    /// person. Only for a worker step.
    pub one_at_a_time: bool,
}

impl Step {
    /// Tells if the lines `history` and `again_model` obey their rules.
    fn good_history(&self) -> bool {
        let (no_history, no_model) = (self.history.is_empty(), self.again_model.is_empty());
        (self.max_tries.is_some() || (no_history && no_model))
            && (self.kind != Kind::Person || no_history)
            && (self.kind == Kind::Worker || no_model)
            && !self.history.iter().any(Vec::is_empty)
            && good_words(self.again_model.values())
    }
}

/// The sheet line `inspector`: the worker that looks at each stop of a run.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Inspector {
    /// The role of the worker. Its rules page is `roles/<role>.md`.
    pub role: String,
    /// The provider of the inspector.
    pub provider: Option<Provider>,
    /// The line `tool:` of an earlier sheet. The check refuses it.
    tool: Option<IgnoredAny>,
    /// The model of the provider.
    pub model: Option<String>,
    /// How much the AI thinks. The provider knows the values.
    pub effort: Option<String>,
    /// How many times the inspector can start one run again.
    pub max_starts: u32,
    /// The cost of a run in dollars at which the inspector starts nothing.
    pub max_dollars: u32,
    /// The steps with a stop that always goes to the person.
    #[serde(default)]
    pub no_start: Vec<String>,
}

/// The sheet block `global_override`: three values for all workers.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Override {
    /// `true`: each worker step and the inspector use the values of the block.
    pub enabled: bool,
    /// The provider for all workers.
    pub provider: Option<Provider>,
    /// The model for all workers.
    pub model: Option<String>,
    /// The effort for all workers.
    pub effort: Option<String>,
}

/// The sheet line `checks`: where the checks before a merge run.
#[derive(Debug, Clone, Copy, Default, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Checks {
    /// GitHub runs them.
    #[default]
    Github,
    /// The command steps run them on this computer.
    Local,
}

/// The sheet block `busy`: a step waits while the load of the computer is too
/// high.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Busy {
    /// A load above this value makes a step wait.
    pub max_load: f64,
    /// A step starts after this time, also with a high load.
    pub max_wait_minutes: f64,
    /// The steps that do not read the load.
    #[serde(default)]
    pub no_wait: Vec<String>,
}

/// The sheet block `conductor`: one yes for a goal also starts its task runs.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Conductor {
    /// The maximum number of task runs at the same time.
    pub max_runs: u32,
    /// The step that fills the queue.
    pub after: String,
    /// The step that comes after it with the block.
    pub next: String,
    /// The step where `resume` of a stopped goal starts again.
    pub again: String,
}

/// The sheet line `auto_start`: the end of a command starts the next run.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AutoStart {
    /// The maximum number of runs at work for an automatic start.
    pub max_runs: u32,
}

/// The maximum value of `max_wait_minutes`: one day.
const DAY_MINUTES: f64 = 1440.0;

/// The full instruction sheet.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Graph {
    /// The name of the first step.
    pub start: String,
    /// The first step of a run for a goal. `None`: the sheet has no `goal` line.
    #[serde(default)]
    pub goal: Option<String>,
    /// The words of the STE checker command. Empty: the sheet has no `ste` line.
    #[serde(default)]
    pub ste: Vec<String>,
    /// Where the checks before a merge run.
    #[serde(default)]
    pub checks: Checks,
    /// Lets a local check run with no Docker image. Code that a worker wrote
    /// can then read the environment of other commands, also tokens.
    #[serde(default)]
    pub macos_checks_let_worker_code_read_tokens: bool,
    /// The line `inspector`. `None`: no worker looks at a stop.
    #[serde(default)]
    pub inspector: Option<Inspector>,
    /// The block `global_override`, if the sheet has it.
    #[serde(default)]
    pub global_override: Option<Override>,
    /// The block `busy`. `None`: no step reads the load.
    #[serde(default)]
    pub busy: Option<Busy>,
    /// The block `conductor`. `None`: a goal ends when its tasks are in the queue.
    #[serde(default)]
    pub conductor: Option<Conductor>,
    /// The line `auto_start`. `None`: no run starts by itself.
    #[serde(default)]
    pub auto_start: Option<AutoStart>,
    /// All the steps, by name.
    pub steps: BTreeMap<String, Step>,
    /// The path of the file of `load`. Empty: the sheet is from no file.
    #[serde(skip)]
    pub sheet: PathBuf,
    /// The role folder of `load`. Empty: as for `sheet`.
    #[serde(skip)]
    pub roles: PathBuf,
}

impl Graph {
    /// Reads a sheet and checks it. `roles` is the folder with the rules pages.
    /// An enabled `global_override` then gives its values to each worker.
    ///
    /// # Errors
    /// Gives an error if the file is not readable, is not a correct sheet, or
    /// does not obey the rules in [`Graph::check`].
    pub fn load(path: &Path, roles: &Path) -> Result<Self> {
        let text = fs::read_to_string(path)
            .with_context(|| format!("cannot read the sheet {}", path.display()))?;
        let mut graph = Self::parse(&text)
            .with_context(|| format!("the sheet {} has an error", path.display()))?;
        graph.check(roles)?;
        path.clone_into(&mut graph.sheet);
        roles.clone_into(&mut graph.roles);
        graph.apply_override();
        graph.link_goal();
        Ok(graph)
    }

    /// Reads the text of a sheet, with no check of its rules.
    ///
    /// # Errors
    /// Gives an error if the text is not a sheet.
    pub fn parse(text: &str) -> Result<Self> {
        Ok(yaml_serde::from_str(text)?)
    }

    /// The limit of the load for the step `name`. `None`: the step does not
    /// read the load.
    #[must_use]
    pub fn busy_for(&self, name: &str) -> Option<&Busy> {
        let busy = self.busy.as_ref();
        busy.filter(|b| !b.no_wait.iter().any(|n| n == name))
    }

    /// Checks the block `busy`.
    fn check_busy(&self) -> Result<()> {
        let Some(busy) = &self.busy else {
            return Ok(());
        };
        let above_0 = |n: f64| n.is_finite() && n > 0.0;
        ensure!(
            above_0(busy.max_load),
            "busy: max_load must be a number above 0"
        );
        ensure!(
            above_0(busy.max_wait_minutes) && busy.max_wait_minutes <= DAY_MINUTES,
            "busy: max_wait_minutes must be a number above 0 and not above {DAY_MINUTES}"
        );
        for name in &busy.no_wait {
            self.step(name).context("busy: no_wait")?;
        }
        Ok(())
    }

    /// Gives the step of `after` the next step of the block `conductor`.
    fn link_goal(&mut self) {
        let Some(line) = &self.conductor else {
            return;
        };
        if let Some(step) = self.steps.get_mut(&line.after) {
            step.next = Some(line.next.clone());
        }
    }

    /// The names of the steps on the path of the lines `next` from `start`, up
    /// to its end. A circle ends the path.
    #[must_use]
    pub fn path(&self, start: &str) -> Vec<&str> {
        let mut found = Vec::new();
        let mut at = self.steps.get_key_value(start);
        while let Some((name, step)) = at.filter(|(n, _)| !found.contains(&n.as_str())) {
            found.push(name.as_str());
            at = step.next.as_ref().and_then(|n| self.steps.get_key_value(n));
        }
        found
    }

    /// Checks the block `conductor`.
    fn check_conductor(&self) -> Result<()> {
        let Some(line) = &self.conductor else {
            return Ok(());
        };
        ensure!(line.max_runs > 0, "conductor: max_runs must be 1 or more");
        for name in [&line.after, &line.next, &line.again] {
            self.step(name).context("conductor")?;
        }
        let goal = self.goal.as_ref();
        let goal = goal.context("conductor: the sheet has no line `goal:`")?;
        ensure!(
            self.step(&line.after)?.next.is_none(),
            "conductor: the step of after has its own line next"
        );
        ensure!(
            self.path(goal).contains(&line.after.as_str()),
            "conductor: the path of a goal does not come to the step of after"
        );
        let path = self.path(&line.next);
        let is_runs = |n: &&str| self.steps.get(*n).is_some_and(|s| s.kind == Kind::Runs);
        let runs: Vec<usize> = (0..path.len()).filter(|i| is_runs(&path[*i])).collect();
        let [at] = runs[..] else {
            bail!("conductor: the path from next needs one step of the type runs");
        };
        ensure!(
            path[at + 1..].contains(&line.again.as_str()),
            "conductor: again must come after the step of the type runs"
        );
        Ok(())
    }

    /// Checks the lines `auto_start` and `ste`.
    fn check_top_lines(&self) -> Result<()> {
        let none = self.auto_start.as_ref().is_some_and(|a| a.max_runs == 0);
        ensure!(!none, "auto_start: max_runs must be 1 or more");
        let ste_words = !self.ste.iter().any(String::is_empty);
        ensure!(ste_words, "the ste line has an empty word");
        Ok(())
    }

    /// Writes the values of an enabled `global_override` into each worker.
    fn apply_override(&mut self) {
        let Some(all) = self.global_override.as_ref().filter(|o| o.enabled) else {
            return;
        };
        let workers = self.steps.values_mut().filter(|s| s.kind == Kind::Worker);
        for step in workers {
            step.provider = all.provider;
            step.model.clone_from(&all.model);
            step.effort.clone_from(&all.effort);
            step.again_model.clear();
        }
        if let Some(line) = &mut self.inspector {
            line.provider = all.provider;
            line.model.clone_from(&all.model);
            line.effort.clone_from(&all.effort);
        }
    }

    /// Lists each line `provider:`, `model:` or `effort:` that a worker step
    /// or the line `inspector` does not have, and each line `tool:` there.
    #[must_use]
    pub fn line_problems(&self) -> Vec<String> {
        let workers = self.steps.iter().filter(|(_, s)| s.kind == Kind::Worker);
        let steps = workers.map(|(name, s)| {
            let set = [s.provider.is_some(), s.model.is_some(), s.effort.is_some()];
            (format!("step {name}"), s.tool.is_some(), set)
        });
        let inspector = self.inspector.iter().map(|l| {
            let set = [l.provider.is_some(), l.model.is_some(), l.effort.is_some()];
            ("the inspector line".to_owned(), l.tool.is_some(), set)
        });
        let mut found = Vec::new();
        for (who, tool, [provider, model, effort]) in steps.chain(inspector) {
            if tool {
                found.push(format!("{who}: write `provider:`, not `tool:`"));
            }
            // The line about `tool:` already asks for the provider.
            let add = missing([provider || tool, model, effort]);
            found.extend(add.map(|lines| format!("{who}: add {lines}")));
        }
        found
    }

    /// Checks the lines `start` and `goal`.
    fn check_first_steps(&self) -> Result<()> {
        self.step(&self.start).context("the start line")?;
        if let Some(goal) = &self.goal {
            self.step(goal).context("the goal line")?;
        }
        Ok(())
    }

    /// Checks the line `inspector`.
    fn check_inspector(&self, roles: &Path) -> Result<()> {
        let Some(line) = &self.inspector else {
            return Ok(());
        };
        let role = &line.role;
        ensure!(
            !is_path(role) && roles.join(format!("{role}.md")).is_file(),
            "the inspector line: there is no rules page for the role {role}. {INIT}"
        );
        for name in &line.no_start {
            self.step(name).context("the inspector line: no_start")?;
        }
        let fine = good_words([&line.model, &line.effort].into_iter().flatten());
        ensure!(fine, "the inspector line: a bad model or effort line");
        Ok(())
    }

    /// Finds errors in the sheet before the work starts.
    ///
    /// # Errors
    /// Gives an error for a step that does not exist, or a worker step with
    /// no rules page. A command step with no commands gives an error. So do a
    /// way back with no maximum, a maximum of 0 and a name that is a path.
    /// A fan part that is not a plain worker step gives an error. So do a bad
    /// `model` or `effort`, and a bad `skip_if` line. `provider`, `model`,
    /// `effort` and `exit_codes: true` give an error on a step that is not a
    /// worker step. So does `error_is_bad: true` on a step that is not a
    /// worker step with `on_bad`.
    ///
    /// A worker step or an `inspector` line with no `provider`, `model` or
    /// `effort` gives an error, and so does a line `tool:` there. An enabled
    /// `global_override` needs its three values.
    ///
    /// A `history` or `again_model` line gives an error on a step with no
    /// `max_tries`. So do a `history` on a person step, a `history` command
    /// with no words, and a bad `again_model`.
    ///
    /// A block `conductor` gives an error for these faults. The `max_runs` is
    /// 0, or a name is not a step. The sheet has no line `goal`, or a path
    /// does not fit. A step of the type `runs` has no line of a different type.
    ///
    /// A block `busy` gives an error for a `max_load` that is not above 0. It
    /// gives one for a `max_wait_minutes` that is not above 0 or is above 1440.
    /// It also gives one for a name in `no_wait` that is not a step.
    ///
    /// A line `auto_start` gives an error for a `max_runs` of 0.
    ///
    /// An empty word in the `ste` line and `next` lines with no end also give
    /// an error.
    ///
    /// A `reset_tries` line gives an error on a step that is not a person
    /// step. It also gives one for a step that does not exist or has no
    /// `max_tries`. An `inspector` line gives an error for a role that is a
    /// path. It gives one for a role with no rules page. It also gives one
    /// for a name in `no_start` that is not a step, and for a bad `model` or
    /// `effort`.
    pub fn check(&self, roles: &Path) -> Result<()> {
        self.check_first_steps()?;
        self.check_inspector(roles)?;
        self.check_override()?;
        self.check_busy()?;
        self.check_conductor()?;
        self.check_top_lines()?;
        for (name, step) in &self.steps {
            for target in [&step.next, &step.on_bad].into_iter().flatten() {
                self.step(target).with_context(|| format!("step {name}"))?;
            }
            if let Some(bad) = &step.on_bad
                && self.step(bad)?.max_tries.is_none()
            {
                bail!("step {name}: on_bad goes to {bad}, which has no max_tries");
            }
            let routes_exit = step.kind == Kind::Command && step.on_bad.is_some();
            ensure!(
                step.on_bad_exit.is_none_or(|code| routes_exit && code != 0),
                "step {name}: on_bad_exit needs a nonzero status and a command with on_bad"
            );
            match (step.kind, &step.role) {
                (Kind::Worker, Some(role)) if !roles.join(format!("{role}.md")).is_file() => {
                    bail!("step {name}: there is no rules page for the role {role}. {INIT}")
                }
                (Kind::Worker, None) => bail!("step {name}: a worker step must have a role"),
                (Kind::Person | Kind::Command | Kind::Fan | Kind::Runs, Some(_)) => {
                    bail!("step {name}: only a worker step has a role")
                }
                _ => {}
            }
            let own = [&step.model, &step.effort];
            let set = step.provider.is_some()
                || step.tool.is_some()
                || step.exit_codes
                || own.iter().any(|o| o.is_some());
            ensure!(
                good_words(own.into_iter().flatten()) && !(set && step.kind != Kind::Worker),
                "step {name}: a bad provider, model, effort or exit_codes line"
            );
            ensure!(
                (step.exit_codes || !step.full_tests)
                    && (step.kind == Kind::Fan || step.keep_if_only.is_empty()),
                "step {name}: full_tests needs exit_codes, and only a fan step has keep_if_only"
            );
            ensure!(
                !step.error_is_bad || (step.kind == Kind::Worker && step.on_bad.is_some()),
                "step {name}: only a worker step with on_bad has error_is_bad"
            );
            ensure!(
                !step.one_at_a_time || step.kind == Kind::Worker,
                "step {name}: only a worker step has one_at_a_time"
            );
            if (step.kind == Kind::Command) == step.run.is_empty() {
                bail!("step {name}: a command step, and only a command step, has run lines");
            }
            ensure!(
                (step.kind == Kind::Fan) != step.fan.is_empty(),
                "step {name}: a fan step, and only a fan step, has a fan line"
            );
            ensure!(
                (matches!(step.kind, Kind::Person | Kind::Worker) || step.skip_if.is_empty())
                    && !step.skip_if.iter().any(Vec::is_empty),
                "step {name}: only a person or worker step has skip_if, and each command must have words"
            );
            ensure!(
                step.good_history(),
                "step {name}: history and again_model need max_tries. Each command of history must have words, and a person step has no history. Only a worker step has again_model, with one good model name for each provider"
            );
            let can_reset = step.kind == Kind::Person || step.reset_tries.is_empty();
            ensure!(can_reset, "step {name}: only a person step has reset_tries");
            for reset in &step.reset_tries {
                let target = self
                    .step(reset)
                    .with_context(|| format!("step {name}: reset_tries"))?;
                ensure!(
                    target.max_tries.is_some(),
                    "step {name}: reset_tries names {reset}, which has no max_tries"
                );
            }
            self.check_fan(name, step)?;
            if step.max_tries == Some(0) || step.run.iter().any(Vec::is_empty) {
                bail!("step {name}: max_tries must be 1 or more, and a command must have words");
            }
            // A paper or a role is one folder or file name, not a path.
            let mut names = step.reads.iter().chain(&step.writes).chain(&step.role);
            if let Some(bad) = names.find(|n| is_path(n)) {
                bail!("step {name}: the name {bad} must not have a `/` or start with a `.`");
            }
            let (mut at, mut hops) = (Some(name), 0);
            while let Some(here) = at {
                hops += 1;
                if hops > self.steps.len() {
                    bail!("step {name}: the next lines go in a circle");
                }
                at = self.step(here)?.next.as_ref();
            }
        }
        let problems = self.line_problems();
        ensure!(problems.is_empty(), "{CHANGES}\n{}", problems.join("\n"));
        Ok(())
    }

    /// Checks the parts of the fan of the step `name`.
    fn check_fan(&self, name: &str, step: &Step) -> Result<()> {
        // A part of a fan only gives a result. The fan step has the paths.
        for part in &step.fan {
            let s = self.step(part).with_context(|| format!("step {name}"))?;
            let plain = s.kind == Kind::Worker && s.writes.is_empty() && s.max_tries.is_none();
            ensure!(
                plain && s.next.is_none() && s.on_bad.is_none() && s.skip_if.is_empty(),
                "step {name}: the fan part {part} must be a worker step with no writes, next, on_bad or max_tries"
            );
        }
        Ok(())
    }

    /// Checks the block `global_override`.
    fn check_override(&self) -> Result<()> {
        let Some(o) = &self.global_override else {
            return Ok(());
        };
        let fine = good_words([&o.model, &o.effort].into_iter().flatten());
        ensure!(fine, "global_override: a bad model or effort line");
        let set = [o.provider.is_some(), o.model.is_some(), o.effort.is_some()];
        if let Some(lines) = missing(set)
            && o.enabled
        {
            bail!("{CHANGES}\nglobal_override: add {lines}");
        }
        Ok(())
    }

    /// Finds one step by its name.
    ///
    /// # Errors
    /// Gives an error if the sheet has no step with this name.
    pub fn step(&self, name: &str) -> Result<&Step> {
        self.steps
            .get(name)
            .with_context(|| format!("there is no step with the name {name}"))
    }
}

/// The names of the lines `provider:`, `model:` and `effort:` that are not
/// set, in this sequence. `None`: each one is set.
fn missing(set: [bool; 3]) -> Option<String> {
    let names = ["`provider:`", "`model:`", "`effort:`"];
    let gone = names.into_iter().zip(set).filter(|(_, set)| !set);
    let gone: Vec<&str> = gone.map(|(name, _)| name).collect();
    (!gone.is_empty()).then(|| gone.join(", "))
}

/// Tells if each given `model` or `effort` value is safe to give to a provider.
///
/// A good value is not empty and does not start with `-`, so the provider
/// cannot read it as a flag. Each character is an ASCII letter, a digit,
/// `.`, `-` or `_`.
fn good_words<'a>(mut values: impl Iterator<Item = &'a String>) -> bool {
    let safe = |c: char| c.is_ascii_alphanumeric() || ".-_".contains(c);
    let good = |v: &String| !v.is_empty() && !v.starts_with('-') && v.chars().all(safe);
    values.all(good)
}

/// Tells if a name of a paper or a role is a path, not one folder or file name.
fn is_path(name: &str) -> bool {
    name.contains(['/', '\\']) || name.starts_with('.')
}
