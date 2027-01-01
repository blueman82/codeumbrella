//! The instruction sheet: the steps of the factory and the rules between them.

use crate::engine::INIT;
use anyhow::{Context, Result, bail, ensure};
use serde::{Deserialize, Serialize, de::IgnoredAny};
use std::{collections::BTreeMap, fs, io::Write as _, path::Path};
use yaml_serde::Value;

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
    /// The role of the worker. Its rules page is `roles/<role>.md`. A fan
    /// step can have the role that each of its parts has.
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
    /// With that script, a stop of such a part at a time limit is no result.
    pub full_tests: bool,
    /// Only for a fan step. If only these papers changed after its last bad
    /// result, the good results of the parts that do not read them stay.
    pub keep_if_only: Vec<String>,
    /// `true`: an error of the worker is a bad result, and the run goes to
    /// `on_bad`. Only for a worker step with `on_bad`.
    pub error_is_bad: bool,
    /// `true`: only one such step works at a time, in all projects of the
    /// person. Only for a worker step and a command step. A command step
    /// uses it only with `checks: local`.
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

/// The block `ask_person`: tells which questions of a run the person gets.
/// With `false`, machine checks can answer that question.
#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct AskPerson {
    /// The question about the tests.
    pub look_at_tests: bool,
    /// The question about the PR.
    pub approval: bool,
}

impl Default for AskPerson {
    fn default() -> Self {
        Self {
            look_at_tests: true,
            approval: true,
        }
    }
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
    /// The block `ask_person`.
    #[serde(default)]
    pub ask_person: AskPerson,
    /// All the steps, by name.
    pub steps: BTreeMap<String, Step>,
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
    fn check_inspector(&self, has: &dyn Fn(&str) -> bool, hint: &str) -> Result<()> {
        let Some(line) = &self.inspector else {
            return Ok(());
        };
        let role = &line.role;
        ensure!(
            !is_path(role) && has(role),
            "the inspector line: there is no rules page for the role {role}.{hint}"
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
        let has = |role: &str| roles.join(format!("{role}.md")).is_file();
        self.check_pages(&has, &format!(" {INIT}"))
    }

    /// The check of [`Graph::check`] for `init --update`. The pages of the
    /// roles in `added` count as there. No cause tells to run the update.
    ///
    /// # Errors
    /// Gives an error as [`Graph::check`] does.
    pub fn check_update(&self, roles: &Path, added: &[&str]) -> Result<()> {
        let has = |role: &str| added.contains(&role) || roles.join(format!("{role}.md")).is_file();
        self.check_pages(&has, "")
    }

    /// `has` tells if a role has its rules page. `hint` ends the cause of a
    /// missing page.
    fn check_pages(&self, has: &dyn Fn(&str) -> bool, hint: &str) -> Result<()> {
        self.check_first_steps()?;
        self.check_inspector(has, hint)?;
        self.check_override()?;
        self.check_busy()?;
        self.check_conductor()?;
        self.check_top_lines()?;
        for (name, step) in &self.steps {
            self.check_step(name, step, has, hint)?;
        }
        let problems = self.line_problems();
        ensure!(problems.is_empty(), "{CHANGES}\n{}", problems.join("\n"));
        Ok(())
    }

    /// Checks one step of the sheet.
    fn check_step(
        &self,
        name: &str,
        step: &Step,
        has: &dyn Fn(&str) -> bool,
        hint: &str,
    ) -> Result<()> {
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
        let shares = |role: &String| {
            let mut parts = step.fan.iter().map(|p| self.steps.get(p));
            parts.all(|p| p.is_none_or(|p| p.role.as_ref() == Some(role)))
        };
        match (step.kind, &step.role) {
            (Kind::Worker, Some(role)) if !has(role) => {
                bail!("step {name}: there is no rules page for the role {role}.{hint}")
            }
            (Kind::Worker, None) => bail!("step {name}: a worker step must have a role"),
            (Kind::Fan, Some(role)) if !shares(role) => {
                bail!("step {name}: a fan has a role only if each of its parts has that role")
            }
            (Kind::Person | Kind::Command | Kind::Runs, Some(_)) => {
                bail!("step {name}: only a worker step and a fan step have a role")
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
            !step.one_at_a_time || matches!(step.kind, Kind::Worker | Kind::Command),
            "step {name}: only a worker step and a command step have one_at_a_time"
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
        let (mut at, mut hops) = (step.next.as_ref(), 0);
        while let Some(here) = at {
            hops += 1;
            if hops >= self.steps.len() {
                bail!("step {name}: the next lines go in a circle");
            }
            at = self.step(here)?.next.as_ref();
        }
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

/// The result of [`merge_sheet`].
#[derive(Debug)]
pub struct SheetMerge {
    /// The new text of the sheet.
    pub text: String,
    /// The lines that tell the person about the merge.
    pub report: Vec<String>,
    /// `true`: the merge replaced or removed something of the person, so the
    /// old sheet must stay as a file.
    pub keep_before: bool,
    /// Why the merge stopped, with one line for each fault. `text` is then the
    /// sheet of the person.
    pub cause: Option<String>,
}

/// The top line with the steps.
const STEPS: &str = "steps";

/// The block that sets one model for all workers.
const GLOBAL_OVERRIDE: &str = "global_override";

/// The block that tells which questions the person gets. Each key in it is a
/// setting.
const ASK_PERSON: &str = "ask_person";

/// The lists of step names in a block: the block and the key.
const NAME_LISTS: [(&str, &str); 2] = [("inspector", "no_start"), ("busy", "no_wait")];

/// The spaces before a key of a step, if no other key shows them.
const STEP_KEY_COLUMN: usize = 4;

/// The spaces before a key of a block, if no other key shows them.
const BLOCK_KEY_COLUMN: usize = 2;

/// The blocks that the person can remove, and then they stay away.
const BLOCKS: [&str; 4] = ["inspector", "busy", GLOBAL_OVERRIDE, ASK_PERSON];

/// The top lines that are maps with their own keys.
const MAPS: [&str; 6] = [
    ASK_PERSON,
    "inspector",
    "busy",
    GLOBAL_OVERRIDE,
    "conductor",
    "auto_start",
];

/// The top lines that are settings.
const TOP_SETTINGS: [&str; 3] = ["checks", "macos_checks_let_worker_code_read_tokens", "ste"];

/// The settings in a step or a block. In a clash, the person wins.
const SETTINGS: [&str; 9] = [
    "provider",
    "model",
    "effort",
    "again_model",
    "max_tries",
    "max_starts",
    "max_dollars",
    "max_load",
    "max_wait_minutes",
];

/// The maximum number of characters of a text in the report.
const SHOWN: usize = 300;

/// Where a map is in the sheet.
#[derive(Clone, Copy, PartialEq)]
enum At<'a> {
    Top,
    Steps,
    Step(&'a str),
    Block(&'a str),
}

impl<'a> At<'a> {
    /// The place of the map of the key `name`. `None`: its value is one piece.
    fn child(self, name: &'a str) -> Option<At<'a>> {
        match self {
            At::Top if name == STEPS => Some(At::Steps),
            At::Top if MAPS.contains(&name) => Some(At::Block(name)),
            At::Steps => Some(At::Step(name)),
            _ => None,
        }
    }

    fn is_setting(self, key: &str) -> bool {
        match self {
            At::Top => TOP_SETTINGS.contains(&key),
            At::Steps => false,
            At::Block(GLOBAL_OVERRIDE) if key == "enabled" => true,
            At::Block(ASK_PERSON) => true,
            At::Step(_) | At::Block(_) => SETTINGS.contains(&key),
        }
    }

    /// The words of the report for the key `name` in this map.
    fn place(self, name: &str) -> String {
        match self {
            At::Top => format!("the line {name}"),
            At::Steps => format!("the step {name}"),
            At::Step(step) => format!("the step {step}"),
            At::Block(block) => format!("the line {block}"),
        }
    }
}

/// One key of a map, with its text.
#[derive(Clone)]
struct Part {
    name: String,
    /// The comments and empty lines before the key. In a one-line map, the
    /// spaces before it.
    lead: String,
    /// The lines of the key and its value. In a one-line map, `key: value`.
    text: String,
    map: Option<Map>,
}

/// A map of the sheet. A one-line map has `flow`.
#[derive(Clone)]
struct Map {
    flow: bool,
    head: String,
    parts: Vec<Part>,
    tail: String,
}

impl Map {
    fn render(&self) -> String {
        let mut text = self.head.clone();
        for (i, part) in self.parts.iter().enumerate() {
            if self.flow && i > 0 {
                text.push(',');
            }
            if self.flow && i > 0 && part.lead.is_empty() {
                text.push(' ');
            }
            text.push_str(&part.lead);
            text.push_str(&part.text);
        }
        text + &self.tail
    }

    fn get(&self, name: &str) -> Option<&Part> {
        self.parts.iter().find(|p| p.name == name)
    }
}

fn indent(line: &str) -> usize {
    line.len()
        .saturating_sub(line.trim_start_matches(' ').len())
}

/// The key token at the start of `text`, and the rest after its `:`.
fn key_of(text: &str) -> Option<(&str, &str)> {
    let end = match text.chars().next()? {
        '"' | '\'' => {
            // The token ends at the first character after the quoted text.
            let (mut scan, mut before) = (Quotes::default(), ' ');
            text.char_indices()
                .find(|&(_, c)| {
                    let quoted = scan.holds(c, before);
                    before = c;
                    !quoted
                })?
                .0
        }
        _ => {
            text.match_indices(':')
                .find(|(i, _)| {
                    text.get(i.saturating_add(1)..)
                        .is_some_and(|r| r.is_empty() || r.starts_with([' ', '\t', '\n', '\r']))
                })?
                .0
        }
    };
    let (token, rest) = text.split_at_checked(end)?;
    Some((token, rest.strip_prefix(':')?))
}

fn name_of(token: &str) -> String {
    yaml_serde::from_str(token).unwrap_or_else(|_| token.to_owned())
}

/// Splits the lines of a block map into its keys, and the lines after them.
fn split_block(body: &str, at: At) -> (Vec<Part>, String) {
    let content = |l: &&str| !l.trim().is_empty() && !l.trim_start().starts_with('#');
    let column = body.lines().find(content).map_or(0, indent);
    let mut parts: Vec<Part> = Vec::new();
    let mut pending = String::new();
    // The end of the `{...}` map of the last key. Each line before it belongs
    // to that key, also at the column of the key.
    let (mut offset, mut open_until) = (0_usize, 0_usize);
    for line in body.split_inclusive('\n') {
        let start = offset;
        offset = offset.saturating_add(line.len());
        let word = line.trim();
        let here = indent(line);
        let inside = start < open_until;
        if !inside && (word.is_empty() || (word.starts_with('#') && here <= column)) {
            pending.push_str(line);
            continue;
        }
        let starts = !inside && here == column && !word.starts_with(['-', ']', '}', '#']);
        if starts && let Some(end) = body.get(start..).and_then(flow_end) {
            open_until = start.saturating_add(end);
        }
        match parts.last_mut() {
            Some(last) if !starts => {
                last.text.push_str(&pending);
                last.text.push_str(line);
                pending.clear();
            }
            _ => {
                let token = key_of(line.trim_start()).map_or(word, |(t, _)| t);
                parts.push(Part {
                    name: name_of(token),
                    lead: std::mem::take(&mut pending),
                    text: line.to_owned(),
                    map: None,
                });
            }
        }
    }
    for part in &mut parts {
        part.map = at
            .child(&part.name)
            .and_then(|child| map_of(&part.text, child));
    }
    (parts, pending)
}

/// The quoted texts of a YAML line, the same for each scan of a sheet.
#[derive(Default)]
struct Quotes {
    open: Option<char>,
    escaped: bool,
    closed_single: bool,
}

impl Quotes {
    /// Reads `c`, which comes after `before`. Tells if `c` is a quote sign or
    /// a part of a quoted text.
    fn holds(&mut self, c: char, before: char) -> bool {
        // `''` in a single-quoted text is one quote of that text.
        let doubled = std::mem::take(&mut self.closed_single) && c == '\'';
        if let Some(q) = self.open {
            if c == q && !self.escaped {
                self.open = None;
                self.closed_single = q == '\'';
            }
            self.escaped = q == '"' && c == '\\' && !self.escaped;
            return true;
        }
        // A quote in a word is text, as in `don't`.
        let starts = doubled || before.is_whitespace() || "[{,:".contains(before);
        if starts && matches!(c, '"' | '\'') {
            self.open = Some(c);
        }
        self.open.is_some()
    }
}

/// The byte after the `}` of the `{...}` map that is the value of the key in
/// the first line of `text`. The map can start on a later line.
fn flow_end(text: &str) -> Option<usize> {
    let first = text.split_inclusive('\n').next()?;
    let (token, _) = key_of(first.trim_start())?;
    let colon = indent(first).checked_add(token.len())?;
    let mut value = text.get(colon.checked_add(1)?..)?;
    // Comments and an anchor can come before the map.
    loop {
        value = value.trim_start();
        let skip = match value.chars().next()? {
            '#' => value.find('\n')?,
            '&' => value.find(char::is_whitespace)?,
            '{' => break,
            _ => return None,
        };
        value = value.get(skip..)?;
    }
    let open = text.len().saturating_sub(value.len());
    let mut depth = 0_u32;
    let (mut scan, mut comment, mut before) = (Quotes::default(), false, ' ');
    for (i, c) in value.char_indices() {
        if comment {
            comment = c != '\n';
        } else if !scan.holds(c, before) {
            match c {
                '#' if before.is_whitespace() => comment = true,
                '{' | '[' => depth = depth.checked_add(1)?,
                '}' | ']' => depth = depth.checked_sub(1)?,
                _ => {}
            }
            if depth == 0 {
                return open.checked_add(i)?.checked_add(1);
            }
        }
        before = c;
    }
    None
}

/// Tells if the key at the start of `text` has a `{...}` map that does not
/// start and end on the line of the key.
fn is_long_map(text: &str) -> bool {
    flow_end(text).is_some_and(|end| text.get(..end).is_some_and(|t| t.contains('\n')))
}

/// One cause for each long map of the sheet `mine` that the default changed,
/// in the sequence of the sheet. The merge cannot read the keys of such a map.
fn long_maps(base: &Map, mine: &Map, new: &Map) -> Vec<String> {
    let text = mine.render();
    let mut found = Vec::new();
    let mut check = |offset: usize, part: &Part, base: Option<&Part>, new: Option<&Part>| {
        let from = text.get(offset.saturating_add(part.lead.len())..);
        if base.map(|p| &p.text) == new.map(|p| &p.text) || !from.is_some_and(is_long_map) {
            return;
        }
        let before = text.get(..offset.saturating_add(part.lead.len()));
        let line = before.unwrap_or_default().matches('\n').count();
        found.push(format!(
            "the map `{}: {{...}}` at line {} is on more than one line. The update cannot merge a change of the new default into it. Write the key and its map on one line.",
            part.name,
            line.saturating_add(1)
        ));
    };
    let mut offset = 0_usize;
    for part in &mine.parts {
        if part.name == STEPS || MAPS.contains(&part.name.as_str()) {
            check(offset, part, base.get(&part.name), new.get(&part.name));
        }
        if part.name == STEPS
            && let Some(steps) = &part.map
        {
            let mut inner = offset
                .saturating_add(part.lead.len())
                .saturating_add(steps.head.len());
            for step in &steps.parts {
                let of = |sheet| steps_of(sheet).and_then(|s| s.get(&step.name));
                check(inner, step, of(base), of(new));
                inner = inner
                    .saturating_add(step.lead.len())
                    .saturating_add(step.text.len());
            }
        }
        offset = offset
            .saturating_add(part.lead.len())
            .saturating_add(part.text.len());
    }
    found
}

/// The map in the value of the key with the lines `text`.
fn map_of(text: &str, at: At) -> Option<Map> {
    if is_long_map(text) {
        return None;
    }
    let first = text.split_inclusive('\n').next()?;
    let body = text.get(first.len()..)?;
    let (_, rest) = key_of(first.trim_start())?;
    let mut value = rest.trim();
    if value.starts_with('&') {
        value = value.split_once(' ').map_or("", |(_, v)| v.trim_start());
    }
    let comments = |b: &str| {
        b.lines()
            .all(|l| l.trim().is_empty() || l.trim_start().starts_with('#'))
    };
    if (value.is_empty() || value.starts_with('#')) && !comments(body) {
        let (parts, tail) = split_block(body, at);
        let head = first.to_owned();
        return Some(Map {
            flow: false,
            head,
            parts,
            tail,
        });
    }
    if !value.starts_with('{') || !comments(body) {
        return None;
    }
    let before = first.len().checked_sub(rest.len())?;
    split_flow(text, before.checked_add(rest.find('{')?)?)
}

/// Splits a one-line map that opens at the byte `open` of `text`.
fn split_flow(text: &str, open: usize) -> Option<Map> {
    let mut depth = 0_u32;
    let (mut scan, mut before) = (Quotes::default(), ' ');
    let mut start = open.saturating_add(1);
    let mut parts = Vec::new();
    for (i, c) in text
        .get(open..)?
        .char_indices()
        .map(|(i, c)| (i.saturating_add(open), c))
    {
        let quoted = scan.holds(c, before);
        before = c;
        if quoted {
            continue;
        }
        match c {
            '{' | '[' => depth = depth.checked_add(1)?,
            '}' | ']' => depth = depth.checked_sub(1)?,
            '\n' => return None,
            _ => {}
        }
        let closed = depth == 0;
        if closed || (c == ',' && depth == 1) {
            let raw = text.get(start..i)?;
            let word = raw.trim();
            if !word.is_empty() {
                let lead = raw.len().saturating_sub(raw.trim_start().len());
                parts.push(Part {
                    name: name_of(key_of(word).map_or(word, |(t, _)| t)),
                    lead: raw.get(..lead)?.to_owned(),
                    text: word.to_owned(),
                    map: None,
                });
            }
            if closed {
                let space = raw.len().saturating_sub(raw.trim_end().len());
                let end = if word.is_empty() {
                    start
                } else {
                    i.saturating_sub(space)
                };
                return Some(Map {
                    flow: true,
                    head: text.get(..=open)?.to_owned(),
                    parts,
                    tail: text.get(end..)?.to_owned(),
                });
            }
            start = i.saturating_add(1);
        }
    }
    None
}

fn sheet_map(text: &str) -> Map {
    let mut text = text.to_owned();
    if !text.is_empty() && !text.ends_with('\n') {
        text.push('\n');
    }
    let (parts, tail) = split_block(&text, At::Top);
    Map {
        flow: false,
        head: String::new(),
        parts,
        tail,
    }
}

/// The anchors (`&`) or aliases (`*`) of a text, with their positions. The
/// lines of a block text, quoted words and comments have none.
fn marks(text: &str, sign: char) -> Vec<(usize, String)> {
    let mut found = Vec::new();
    let mut block: Option<usize> = None;
    let mut offset = 0_usize;
    for line in text.split_inclusive('\n') {
        let start = offset;
        offset = offset.saturating_add(line.len());
        if block.is_some_and(|column| line.trim().is_empty() || indent(line) > column) {
            continue;
        }
        let (mut scan, mut before, mut last) = (Quotes::default(), ' ', "");
        for (i, c) in line.char_indices() {
            let quoted = scan.holds(c, before);
            if !quoted && c == '#' && before.is_whitespace() {
                break;
            } else if !quoted && c == sign && " [{,".contains(before) {
                let rest = line.get(i.saturating_add(1)..).unwrap_or_default();
                let end = rest.find(|c: char| c.is_whitespace() || ",[]{}".contains(c));
                let name = rest.get(..end.unwrap_or(rest.len())).unwrap_or_default();
                if !name.is_empty() {
                    found.push((start.saturating_add(i), name.to_owned()));
                }
            }
            if !c.is_whitespace() {
                last = line
                    .get(i..i.saturating_add(c.len_utf8()))
                    .unwrap_or_default();
            }
            before = c;
        }
        // `|`, `>` and their signs at the end open a block text.
        let word = line.split_whitespace().next_back().unwrap_or_default();
        let opens = word.starts_with(['|', '>']) && !last.is_empty();
        block = opens.then(|| indent(line));
    }
    found
}

/// The lines that `mine` added to `base` and `new` does not have. A line of
/// `mine` in the place of a line of `base` is a change, not an added line.
fn added_lines(base: &str, mine: &str, new: &str) -> String {
    let full = |l: &&str| !l.trim().is_empty();
    let base: Vec<&str> = base.lines().filter(full).collect();
    let mut left = base.as_slice();
    let mut fresh = Vec::new();
    let mut own = Vec::new();
    // `None` is the end of the two texts.
    for line in mine.lines().filter(full).map(Some).chain([None]) {
        let gone = match line {
            Some(line) => left.iter().position(|b| *b == line),
            None => Some(left.len()),
        };
        match gone {
            Some(gone) => {
                own.extend(fresh.drain(..).skip(gone));
                left = left.get(gone.saturating_add(1)..).unwrap_or_default();
            }
            None => fresh.extend(line),
        }
    }
    own.into_iter()
        .filter(|l| !new.lines().any(|n| n.trim_end() == l.trim_end()))
        .flat_map(|l| [l, "\n"])
        .collect()
}

/// Where the comment of a line starts: at a `#` out of quoted text, at the
/// start of the line or after a space or a tab.
fn comment_start(line: &str) -> Option<usize> {
    let (mut scan, mut before) = (Quotes::default(), ' ');
    line.char_indices()
        .find(|&(_, c)| {
            let starts = !scan.holds(c, before) && c == '#' && before.is_whitespace();
            before = c;
            starts
        })
        .map(|(at, _)| at)
}

/// The comments of a text: each one from its `#` to the end of its line.
fn comments(text: &str) -> impl Iterator<Item = &str> {
    text.lines()
        .filter_map(|line| comment_start(line).and_then(|at| line.get(at..)))
        .map(str::trim_end)
}

/// The text with a space for each byte of a comment, so that offsets stay.
fn without_comments(text: &str) -> String {
    let code = |line: &str| {
        let (head, comment) = comment_start(line)
            .and_then(|at| line.split_at_checked(at))
            .unwrap_or((line, ""));
        head.to_owned() + &" ".repeat(comment.len())
    };
    text.split_inclusive('\n').map(code).collect()
}

/// Writes a file that the call makes. A link at this path goes away first, so
/// the write follows no link.
fn write_new(path: &Path, text: &str) -> std::io::Result<()> {
    match fs::remove_file(path) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Err(e),
        _ => {}
    }
    fs::File::create_new(path)?.write_all(text.as_bytes())
}

/// The lines of `text` that are only a comment.
fn comment_lines(text: &str) -> String {
    text.split_inclusive('\n')
        .filter(|l| l.trim_start().starts_with('#'))
        .collect()
}

/// The lines of `text` that `other` does not have, as one text for the report.
fn shown(text: &str, other: &str) -> String {
    let mut others: Vec<&str> = other.lines().map(str::trim).collect();
    let mut own = Vec::new();
    for line in text.lines().map(str::trim).filter(|l| !l.is_empty()) {
        match others.iter().position(|o| *o == line) {
            Some(at) => drop(others.remove(at)),
            None => own.push(line),
        }
    }
    if own.is_empty() {
        return "(no line)".to_owned();
    }
    cut(&own.join(" "))
}

fn cut(text: &str) -> String {
    match text.char_indices().nth(SHOWN) {
        Some((end, _)) => format!("{} ...", text.get(..end).unwrap_or_default()),
        None => text.to_owned(),
    }
}

/// The lines of a key as one line.
fn one_line(text: &str) -> String {
    let lines = text.lines().map(str::trim).filter(|l| !l.is_empty());
    cut(&lines.collect::<Vec<_>>().join(" "))
}

/// The text `mine` with the anchor that `new` has before its value.
fn with_anchor(mine: &str, new: &str) -> String {
    let parts = || {
        let (token, rest) = key_of(new.trim_start())?;
        let anchor = rest.split_whitespace().next()?;
        let anchor = anchor.starts_with('&').then_some(anchor)?;
        let (own_token, own) = key_of(mine.trim_start())?;
        let value = own.trim_start_matches(' ');
        let value = match value.strip_prefix('&') {
            Some(v) => v.split_once(' ').map_or("", |(_, v)| v),
            None => value,
        };
        let head = mine.get(..indent(mine))?;
        (token == own_token).then(|| format!("{head}{token}: {anchor} {value}"))
    };
    parts().unwrap_or_else(|| mine.to_owned())
}

/// A map with the other layout, so that its keys merge with those of `to`.
/// `None`: a value has more than one line, or the map has a comment, so it
/// cannot be in one line.
fn relayout(map: &Map, to: &Map) -> Option<Map> {
    if to.flow && comments(&map.render()).next().is_some() {
        return None;
    }
    let column = to
        .parts
        .first()
        .map_or(STEP_KEY_COLUMN, |p| indent(&p.text));
    let mut parts = map.parts.clone();
    for part in &mut parts {
        let word = part.text.trim();
        if to.flow {
            if word.contains('\n') {
                return None;
            }
            part.text = word.to_owned();
            " ".clone_into(&mut part.lead);
        } else {
            part.text = format!("{:column$}{word}\n", "");
            part.lead.clear();
        }
    }
    // A comment after a one-line map stays in the block map.
    let tail = if map.flow && !to.flow {
        let pad = " ".repeat(column);
        let indented = comments(&map.tail).flat_map(|c| [&pad, c, "\n"]);
        indented.collect()
    } else {
        to.tail.clone()
    };
    Some(Map {
        flow: to.flow,
        head: to.head.clone(),
        parts,
        tail,
    })
}

/// A step or a top line that the person removed and the default changed.
struct Back {
    step: bool,
    name: String,
}

/// The merge of one sheet, and the lines of its report.
#[derive(Default)]
struct Merge {
    temp: std::path::PathBuf,
    /// Place, text of the person and new default, for each clash of a setting.
    clashes: Vec<(String, String, String)>,
    /// Place, text of the person and new text, for each replaced change.
    replaced: Vec<(String, String, String)>,
    new_settings: Vec<String>,
    /// The lines of the removed blocks, which come before the other ones.
    removed_blocks: Vec<String>,
    removed_settings: Vec<String>,
    removed_lines: Vec<String>,
    back: Vec<Back>,
}

impl Merge {
    /// Merges one piece of text with git. `None`: a clash.
    fn git(&self, base: &str, mine: &str, new: &str) -> Result<Option<String>> {
        if mine == new {
            return Ok(Some(mine.to_owned()));
        }
        let paths = ["mine", "base", "new"].map(|n| self.temp.join(n));
        for (path, text) in paths.iter().zip([mine, base, new]) {
            let end = if text.is_empty() || text.ends_with('\n') {
                ""
            } else {
                "\n"
            };
            write_new(path, &format!("{text}{end}"))
                .with_context(|| format!("cannot write {}", path.display()))?;
        }
        let output = std::process::Command::new("git")
            .args(["merge-file", "-p", "--diff3"])
            .args(&paths)
            .output()
            .context("cannot start git merge-file")?;
        match output.status.code() {
            Some(0) => {
                let mut text = String::from_utf8(output.stdout)?;
                // An empty new text does not take the line end of the text of the person.
                if ![mine, new].iter().any(|t| t.ends_with('\n')) && text.ends_with('\n') {
                    text.pop();
                }
                Ok(Some(text))
            }
            Some(1..=127) => Ok(None),
            _ => bail!("git merge-file gave an error: {}", output.status),
        }
    }

    /// The comments before a key.
    fn lead(&mut self, base: &str, mine: &str, new: &str) -> Result<String> {
        if let Some(text) = self.git(base, mine, new)? {
            return Ok(text);
        }
        // Lines that only the person added stay.
        let text = new.to_owned() + &added_lines(base, mine, new);
        if !base.lines().all(|l| mine.lines().any(|m| m == l)) {
            let place = "a comment".to_owned();
            self.replaced
                .push((place, shown(mine, &text), shown(new, mine)));
        }
        Ok(text)
    }

    /// Notes each comment of the person that the result does not have and
    /// that no replaced change of the report shows.
    fn lost_comments(&mut self, base: &str, mine: &str, text: &str) {
        for comment in comments(mine) {
            let kept = base.contains(comment) || text.contains(comment);
            if !kept && !self.replaced.iter().any(|r| r.1.contains(comment)) {
                let place = "a comment".to_owned();
                self.replaced
                    .push((place, cut(comment), "(no line)".to_owned()));
            }
        }
    }

    /// Merges a key that the person and the new default have.
    fn part(&mut self, at: At, base: Option<&Part>, mine: &Part, new: &Part) -> Result<Part> {
        let base_lead = base.map_or("", |b| &b.lead);
        let lead = if mine.lead == new.lead {
            mine.lead.clone()
        } else {
            self.lead(base_lead, &mine.lead, &new.lead)?
        };
        if base.is_some_and(|b| b.text == new.text) {
            return Ok(Part {
                lead,
                ..mine.clone()
            });
        }
        if let (Some(m), Some(n), Some(child)) = (&mine.map, &new.map, at.child(&new.name)) {
            let base_map = base.and_then(|b| b.map.as_ref());
            let same = |map: &Map, to: &Map| {
                if map.flow == to.flow {
                    Some(map.clone())
                } else {
                    relayout(map, to)
                }
            };
            // The default has the layout. If the map of the person cannot
            // take it, the default takes the layout of the person.
            let pair = same(m, n)
                .map(|m| (m, n.clone()))
                .or_else(|| same(n, m).map(|n| (m.clone(), n)));
            if let Some((m, n)) = pair {
                let base_map = base_map.and_then(|b| same(b, &n));
                let map = self.map(child, base_map.as_ref(), &m, &n)?;
                return Ok(Part {
                    name: new.name.clone(),
                    lead,
                    text: map.render(),
                    map: Some(map),
                });
            }
        }
        let old = base.map_or("", |b| &b.text);
        let names = matches!(
            at,
            At::Block(block) if NAME_LISTS.contains(&(block, new.name.as_str()))
        );
        // The names get their own merge after this one. The comments that
        // the person added stay.
        let text = if names {
            new.text.clone() + &comment_lines(&added_lines(old, &mine.text, &new.text))
        } else {
            match self.git(old, &mine.text, &new.text)? {
                Some(text) if text == new.text => {
                    return Ok(Part {
                        lead,
                        ..new.clone()
                    });
                }
                Some(text) if text == mine.text => {
                    return Ok(Part {
                        lead,
                        ..mine.clone()
                    });
                }
                Some(text) => text,
                None => {
                    let place = at.place(&new.name);
                    let pair = (shown(&mine.text, &new.text), shown(&new.text, &mine.text));
                    if at.is_setting(&new.name) {
                        self.clashes.push((place, pair.0, pair.1));
                        with_anchor(&mine.text, &new.text)
                    } else {
                        self.replaced.push((place, pair.0, pair.1));
                        return Ok(Part {
                            lead,
                            ..new.clone()
                        });
                    }
                }
            }
        };
        Ok(Part {
            name: new.name.clone(),
            lead,
            map: at.child(&new.name).and_then(|c| map_of(&text, c)),
            text,
        })
    }

    /// Merges two maps with the map of the default of before.
    fn map(&mut self, at: At, base: Option<&Map>, mine: &Map, new: &Map) -> Result<Map> {
        let head = self.git(base.map_or(&new.head, |b| &b.head), &mine.head, &new.head)?;
        let head = head.unwrap_or_else(|| {
            let place = match at {
                At::Step(_) | At::Block(_) => at.place(""),
                At::Top | At::Steps => "a comment".to_owned(),
            };
            let pair = (shown(&mine.head, &new.head), shown(&new.head, &mine.head));
            self.replaced.push((place, pair.0, pair.1));
            new.head.clone()
        });
        let tail = if mine.tail == new.tail {
            mine.tail.clone()
        } else if at == At::Top || !mine.flow {
            let old = base.map_or("", |b| &b.tail);
            self.lead(old, &mine.tail, &new.tail)?
        } else if base.is_some_and(|b| b.tail == new.tail) {
            mine.tail.clone()
        } else {
            new.tail.clone()
        };
        let mut parts = Vec::new();
        for n in &new.parts {
            let b = base.and_then(|b| b.get(&n.name));
            match mine.get(&n.name) {
                Some(m) => parts.push(self.part(at, b, m, n)?),
                None => match b {
                    None => {
                        self.added(at, n);
                        parts.push(n.clone());
                    }
                    Some(b) if b.text != n.text && self.comes_back(at, n) => parts.push(n.clone()),
                    Some(_) => {}
                },
            }
        }
        // The keys that only the person has.
        let mut comments = String::new();
        for (i, m) in mine.parts.iter().enumerate() {
            if new.get(&m.name).is_some() {
                continue;
            }
            if let Some(b) = base.and_then(|b| b.get(&m.name)) {
                self.removed(at, b, m);
                let own = m.lead.split_inclusive('\n');
                let own = own.filter(|l| l.trim().starts_with('#') && !b.lead.contains(l.trim()));
                comments.extend(own);
                continue;
            }
            let before = mine.parts.get(..i).unwrap_or_default();
            let anchor = before
                .iter()
                .rev()
                .find_map(|p| parts.iter().position(|r| r.name == p.name));
            let mut to = anchor.map_or(0, |a| a.saturating_add(1));
            // The new keys of the default at this position come first.
            while anchor.is_some()
                && parts.get(to).is_some_and(|p| {
                    mine.get(&p.name).is_none() && base.is_none_or(|b| b.get(&p.name).is_none())
                })
            {
                to = to.saturating_add(1);
            }
            parts.insert(to, m.clone());
        }
        let mut map = Map {
            flow: new.flow,
            head,
            parts,
            tail,
        };
        if !comments.is_empty() {
            map.tail.insert_str(0, &comments);
        }
        Ok(map)
    }

    /// Notes a setting that the new default adds.
    fn added(&mut self, at: At, part: &Part) {
        let name = &part.name;
        let line = match at {
            At::Top if BLOCKS.contains(&name.as_str()) || at.is_setting(name) => {
                format!("New setting: {name}, with the default value.")
            }
            At::Block(block) if at.is_setting(name) => {
                format!("New setting: {name}, in the line {block}, with the default value.")
            }
            _ => return,
        };
        self.new_settings.push(line);
    }

    /// Tells if a key that the person removed comes back after the default
    /// changed it.
    fn comes_back(&mut self, at: At, new: &Part) -> bool {
        let name = &new.name;
        if at.is_setting(name) || (at == At::Top && BLOCKS.contains(&name.as_str())) {
            return false;
        }
        match at {
            At::Top | At::Steps => self.back.push(Back {
                step: at == At::Steps,
                name: name.clone(),
            }),
            At::Step(_) | At::Block(_) => {
                let pair = ("(no line)".to_owned(), shown(&new.text, ""));
                self.replaced.push((at.place(name), pair.0, pair.1));
            }
        }
        true
    }

    /// Notes a key of the person that the new default does not have.
    fn removed(&mut self, at: At, base: &Part, mine: &Part) {
        let name = &mine.name;
        let changed = base.text != mine.text;
        let value = one_line(&mine.text);
        let place = match at {
            At::Top => String::new(),
            _ => format!(", in {}", at.place("")),
        };
        match at {
            At::Steps => {
                self.removed_lines.push(format!("Removed step: {name}."));
                let (Some(m), Some(b)) = (&mine.map, &base.map) else {
                    return;
                };
                for part in &m.parts {
                    let old = b.get(&part.name);
                    if old.is_none_or(|o| o.text != part.text) {
                        let empty = Part {
                            text: String::new(),
                            ..part.clone()
                        };
                        self.removed(At::Step(name), old.unwrap_or(&empty), part);
                    }
                }
            }
            At::Top if BLOCKS.contains(&name.as_str()) => {
                let parts = mine.map.as_ref().map_or(&[][..], |m| &m.parts);
                let off = parts
                    .iter()
                    .find(|p| name == GLOBAL_OVERRIDE && p.text.trim() == "enabled: false");
                let words = match off {
                    Some(p) => p.text.trim().to_owned(),
                    None => parts
                        .iter()
                        .map(|p| one_line(&p.text))
                        .collect::<Vec<_>>()
                        .join(", "),
                };
                let line = format!("Removed setting: {name}. Your value: {words}.");
                self.removed_blocks.push(line);
            }
            _ if at.is_setting(name) => {
                if changed || !matches!(at, At::Step(_)) {
                    let line = format!("Removed setting: {name}{place}. Your value: {value}.");
                    self.removed_settings.push(line);
                }
            }
            _ if changed => {
                let line = format!("Removed line: {name}{place}. Your value: {value}.");
                self.removed_lines.push(line);
            }
            _ => {}
        }
    }

    /// Takes out each step and top line that came back, but needs a step or an
    /// anchor that the sheet does not have. Gives the lines about them.
    fn settle(&mut self, sheet: &mut Map, new: &Value) -> Vec<String> {
        let mut away: Vec<(Back, Part)> = Vec::new();
        let mut back = std::mem::take(&mut self.back);
        while let Some(i) = {
            let names = step_names(sheet, &back).unwrap_or_default();
            back.iter().position(|b| {
                find(sheet, b).is_some_and(|p| missing_need(sheet, &names, b, p, new).is_some())
            })
        } {
            let gone = back.remove(i);
            let parts = if gone.step {
                let steps = sheet.parts.iter_mut().find(|p| p.name == STEPS);
                steps.and_then(|s| s.map.as_mut()).map(|m| &mut m.parts)
            } else {
                Some(&mut sheet.parts)
            };
            if let Some(parts) = parts
                && let Some(at) = parts.iter().position(|p| p.name == gone.name)
            {
                away.push((gone, parts.remove(at)));
            }
            rerender(sheet);
        }
        let mut lines = Vec::new();
        for gone in &back {
            if gone.step {
                let name = &gone.name;
                lines.push(format!(
                    "Back again: the step {name}. The default changed it."
                ));
            } else if let Some(part) = find(sheet, gone) {
                let pair = ("(no line)".to_owned(), shown(&part.text, ""));
                self.replaced
                    .push((At::Top.place(&gone.name), pair.0, pair.1));
            }
        }
        let names = step_names(sheet, &back).unwrap_or_default();
        for (gone, part) in &away {
            let need = missing_need(sheet, &names, gone, part, new).unwrap_or_default();
            let at = if gone.step { At::Steps } else { At::Top };
            let what = at.place(&gone.name);
            lines.push(format!(
                "Stays away: {what}. It needs {need}, which the sheet does not have."
            ));
        }
        self.back = back;
        lines
    }
}

fn find<'a>(sheet: &'a Map, key: &Back) -> Option<&'a Part> {
    let map = if key.step { steps_of(sheet)? } else { sheet };
    map.get(&key.name)
}

fn steps_of(sheet: &Map) -> Option<&Map> {
    sheet.get(STEPS)?.map.as_ref()
}

fn rerender(sheet: &mut Map) {
    for part in &mut sheet.parts {
        if let Some(map) = &mut part.map {
            for child in &mut map.parts {
                if let Some(inner) = &child.map {
                    child.text = inner.render();
                }
            }
            part.text = map.render();
        }
    }
}

/// The words of a value: one word, or a list of words.
fn words(value: Option<&Value>) -> Vec<String> {
    match value {
        Some(Value::String(word)) => vec![word.clone()],
        Some(Value::Sequence(list)) => list
            .iter()
            .filter_map(|v| v.as_str().map(str::to_owned))
            .collect(),
        _ => Vec::new(),
    }
}

/// The words of the values of `lines` in a map value.
fn words_of(value: Option<&Value>, lines: &[&str]) -> Vec<String> {
    let of = |line: &&str| words(value.and_then(|v| v.get(*line)));
    lines.iter().flat_map(of).collect()
}

/// The first step or anchor in the text of `part` that the sheet does not have.
fn missing_need(
    sheet: &Map,
    steps: &[String],
    key: &Back,
    part: &Part,
    new: &Value,
) -> Option<String> {
    let value = if key.step {
        new.get(STEPS).and_then(|s| s.get(key.name.as_str()))
    } else {
        new.get(key.name.as_str())
    };
    let names = if key.step {
        words_of(value, &["next", "on_bad", "fan", "reset_tries"])
    } else if key.name == "goal" {
        words(value)
    } else if key.name == "conductor" {
        words_of(value, &["after", "next", "again"])
    } else {
        Vec::new()
    };
    let after = part.text.find(':').unwrap_or(0);
    let tail = part.text.get(after..).unwrap_or_default();
    let mut found: Vec<(usize, String)> = names
        .iter()
        .filter(|n| !steps.contains(n))
        .map(|n| {
            (
                after.saturating_add(tail.find(n.as_str()).unwrap_or(0)),
                format!("the step {n}"),
            )
        })
        .collect();
    let anchors = marks(&sheet.render(), '&');
    for (at, alias) in marks(&part.text, '*') {
        if !anchors.iter().any(|(_, a)| *a == alias) {
            found.push((at, format!("the anchor &{alias}")));
        }
    }
    found.into_iter().min().map(|(_, what)| what)
}

/// The names of the steps of the sheet. If the merge cannot read `steps` key by
/// key, they come from the read values of the sheet, without the top lines in
/// `back`, which can still need an anchor.
fn step_names(sheet: &Map, back: &[Back]) -> Result<Vec<String>, yaml_serde::Error> {
    if let Some(steps) = steps_of(sheet) {
        return Ok(steps.parts.iter().map(|p| p.name.clone()).collect());
    }
    let mut rest = sheet.clone();
    rest.parts
        .retain(|p| !back.iter().any(|b| !b.step && b.name == p.name));
    let value: Value = yaml_serde::from_str(&rest.render())?;
    Ok(keys(value.get(STEPS))
        .into_iter()
        .map(str::to_owned)
        .collect())
}

/// Gives `no_start` and `no_wait` the names of the new default, and then the
/// names that the person added. Gives the lines about them, and `true` if a
/// name of the person changed.
fn merge_names(
    sheet: &mut Map,
    present: &[String],
    base: &Value,
    mine: &Value,
    new: &Value,
) -> (Vec<String>, bool) {
    let mut lines = Vec::new();
    let mut changed = false;
    for (block, key) in NAME_LISTS {
        let list = |v: &Value| words(v.get(block).and_then(|b| b.get(key)));
        let (old, own, defaults) = (list(base), list(mine), list(new));
        if new.get(block).and_then(|b| b.get(key)).is_none() {
            continue;
        }
        let steps: Vec<String> = defaults
            .iter()
            .chain(
                own.iter()
                    .filter(|n| !old.contains(n) && !defaults.contains(n)),
            )
            .filter(|n| present.contains(n))
            .cloned()
            .collect();
        for name in own.iter().filter(|n| !present.contains(n)) {
            lines.push(format!(
                "Removed name: {name}, in {key}. The sheet has no such step."
            ));
            changed = true;
        }
        let Some(part) = sheet.parts.iter_mut().find(|p| p.name == block) else {
            continue;
        };
        let Some(map) = &mut part.map else {
            continue;
        };
        if mine.get(block).is_some() {
            for name in steps.iter().filter(|n| !own.contains(n)) {
                let word = if old.contains(name) {
                    changed = true;
                    "Back again"
                } else {
                    "New"
                };
                lines.push(if block == "busy" {
                    format!("{word}: the step {name} does not wait for the load.")
                } else {
                    format!("{word}: the inspector does not start the step {name}.")
                });
            }
        }
        set_names(map, key, &steps);
        part.text = map.render();
    }
    (lines, changed)
}

/// Writes the list `names` as the value of `key` in a block.
fn set_names(map: &mut Map, key: &str, names: &[String]) {
    let list = format!("[{}]", names.join(", "));
    let column = map
        .parts
        .first()
        .map_or(BLOCK_KEY_COLUMN, |p| indent(&p.text));
    let line = if map.flow {
        format!("{key}: {list}")
    } else {
        format!("{:column$}{key}: {list}\n", "")
    };
    let Some(part) = map.parts.iter_mut().find(|p| p.name == key) else {
        if !names.is_empty() {
            map.parts.push(Part {
                name: key.to_owned(),
                lead: if map.flow {
                    " ".to_owned()
                } else {
                    String::new()
                },
                text: line,
                map: None,
            });
        }
        return;
    };
    // A line that does not parse alone, such as one with an alias, gets the list.
    let value = yaml_serde::from_str::<Value>(part.text.trim());
    if value.is_ok_and(|v| words(v.get(key)) == names) {
        return;
    }
    // A comment can have brackets, so they do not count.
    let code = without_comments(&part.text);
    let brackets = code.find('[').zip(code.find(']'));
    match brackets.filter(|(a, b)| a < b) {
        Some((open, close)) => part.text.replace_range(open..=close, &list),
        // The comments of a block list stay after the new line.
        None => part.text = line + &comment_lines(&part.text),
    }
}

/// The names of the steps to which a path goes.
fn reach(sheet: &Value) -> std::collections::BTreeSet<String> {
    let conductor = sheet.get("conductor");
    let roots = [
        sheet.get("start"),
        sheet.get("goal"),
        conductor.and_then(|c| c.get("next")),
        conductor.and_then(|c| c.get("again")),
    ];
    let mut todo: Vec<String> = roots.into_iter().flat_map(words).collect();
    let mut found = std::collections::BTreeSet::new();
    while let Some(name) = todo.pop() {
        let step = sheet.get(STEPS).and_then(|s| s.get(name.as_str()));
        if let Some(step) = step
            && found.insert(name)
        {
            todo.extend(words_of(Some(step), &["next", "on_bad", "fan"]));
        }
    }
    found
}

/// The names of the keys of a map value.
fn keys(value: Option<&Value>) -> Vec<&str> {
    let map = value.and_then(Value::as_mapping);
    map.map_or_else(Vec::new, |m| m.keys().filter_map(Value::as_str).collect())
}

/// Tells if two values differ in a key that is not a setting.
fn differs(at: At, one: Option<&Value>, two: Option<&Value>) -> bool {
    let (Some(a), Some(b)) = (one, two) else {
        return one.is_some() || two.is_some();
    };
    if a.as_mapping().is_none() || b.as_mapping().is_none() {
        return a != b;
    }
    let mut all = keys(one);
    all.extend(keys(two));
    all.iter()
        .any(|k| !at.is_setting(k) && a.get(*k) != b.get(*k))
}

/// The list of the steps and top lines that differ from the new default.
fn own_parts(sheet: &Value, new: &Value) -> Vec<String> {
    let mut found: Vec<String> = Vec::new();
    let (steps, defaults) = (sheet.get(STEPS), new.get(STEPS));
    let mut names = keys(steps);
    names.extend(keys(defaults));
    for name in names {
        let one = steps.and_then(|s| s.get(name));
        let two = defaults.and_then(|s| s.get(name));
        if differs(At::Step(name), one, two) && !found.iter().any(|f| f == name) {
            found.push(name.to_owned());
        }
    }
    let mut lines = keys(Some(sheet));
    lines.extend(keys(Some(new)));
    for name in lines {
        let skip = name == STEPS || TOP_SETTINGS.contains(&name);
        let line = format!("the line {name}");
        if !skip
            && differs(At::Block(name), sheet.get(name), new.get(name))
            && !found.contains(&line)
        {
            found.push(line);
        }
    }
    found
}

/// Merges the sheet `mine` of a project with the new default `new`. `base` is
/// the default of before. It makes the folder `temp` for git and removes it.
/// It does not run the check of the sheet.
///
/// # Errors
/// Gives an error if the folder `temp` is there or cannot be made, or if git
/// does not start or gives an error.
pub fn merge_sheet(temp: &Path, base: &str, mine: &str, new: &str) -> Result<SheetMerge> {
    fs::create_dir(temp).with_context(|| format!("cannot make {}", temp.display()))?;
    let done = merge_in(temp, base, mine, new);
    fs::remove_dir_all(temp).with_context(|| format!("cannot remove {}", temp.display()))?;
    done
}

fn merge_in(temp: &Path, base: &str, mine: &str, new: &str) -> Result<SheetMerge> {
    let as_is = |text: &str| SheetMerge {
        text: text.to_owned(),
        report: Vec::new(),
        keep_before: false,
        cause: None,
    };
    let stopped = |cause: String| SheetMerge {
        cause: Some(cause),
        ..as_is(mine)
    };
    let unreadable =
        |error: yaml_serde::Error| stopped(format!("the merged sheet is not readable: {error}"));
    // A sheet that is no map has no keys. The check then tells the fault. The
    // check also reads some sheets that have no read values, such as one with a
    // step two times. The merge cannot keep the walls in such a sheet.
    let own = match yaml_serde::from_str::<Value>(mine) {
        Ok(own) if own.as_mapping().is_some() => own,
        Err(error) if Graph::parse(mine).is_ok() => return Ok(unreadable(error)),
        _ => return Ok(as_is(mine)),
    };
    let old: Value = yaml_serde::from_str(base).context("the default of before is not YAML")?;
    let fresh: Value = yaml_serde::from_str(new).context("the new default is not YAML")?;
    let (b, m, n) = (sheet_map(base), sheet_map(mine), sheet_map(new));
    let causes = long_maps(&b, &m, &n);
    if !causes.is_empty() {
        return Ok(stopped(causes.join("\n")));
    }
    let mut merge = Merge {
        temp: temp.to_owned(),
        ..Merge::default()
    };
    let mut sheet = if base == new {
        m
    } else {
        merge.map(At::Top, Some(&b), &m, &n)?
    };
    let stays = merge.settle(&mut sheet, &fresh);
    let present = match step_names(&sheet, &merge.back) {
        Ok(present) => present,
        Err(error) => return Ok(unreadable(error)),
    };
    let before_names = sheet.render();
    let (names, names_changed) = merge_names(&mut sheet, &present, &old, &own, &fresh);
    let mut text = sheet.render();
    if text == before_names && base == new {
        mine.clone_into(&mut text);
    } else if text == before_names && base == mine {
        new.clone_into(&mut text);
    }
    merge.lost_comments(base, mine, &text);
    let result = yaml_serde::from_str::<Value>(&text).ok();
    let lost = result.as_ref().map_or_else(Vec::new, |result| {
        let (reached, had_mine, had_new) = (reach(result), reach(&own), reach(&fresh));
        keys(result.get(STEPS))
            .into_iter()
            .filter(|n| !reached.contains(*n) && (had_mine.contains(*n) || had_new.contains(*n)))
            .map(|n| {
                format!(
                    "No path goes to the step {n}, so it does not run. Write its name into a line `next` of a different step."
                )
            })
            .collect()
    });
    let differ = result.map_or_else(Vec::new, |result| own_parts(&result, &fresh));
    let keep_before = base != mine
        && (names_changed
            || !merge.replaced.is_empty()
            || !merge.removed_blocks.is_empty()
            || !merge.removed_settings.is_empty()
            || !merge.removed_lines.is_empty()
            || !merge.back.is_empty());
    let report = report(merge, names, stays, lost, &differ);
    Ok(SheetMerge {
        text,
        report,
        keep_before,
        cause: None,
    })
}

/// The lines of the report, in their sequence.
fn report(
    merge: Merge,
    names: Vec<String>,
    stays: Vec<String>,
    lost: Vec<String>,
    differ: &[String],
) -> Vec<String> {
    // The line of each removed item in the report starts with `Removed`.
    let lists = [
        &merge.removed_blocks,
        &merge.removed_settings,
        &merge.removed_lines,
        &names,
    ];
    let removed = lists
        .into_iter()
        .flatten()
        .filter(|l| l.starts_with("Removed"))
        .count();
    let counts: Vec<String> = [(removed, "removed"), (merge.replaced.len(), "replaced")]
        .into_iter()
        .filter_map(|(count, what)| match count {
            0 => None,
            1 => Some(format!("1 is {what}")),
            n => Some(format!("{n} are {what}")),
        })
        .collect();
    let mut head = if counts.is_empty() {
        "Your settings: all kept.".to_owned()
    } else {
        format!("Your settings: {}.", counts.join(", "))
    };
    let count = merge.clashes.len();
    let changed = match merge.clashes.as_slice() {
        [] => String::new(),
        [(place, ..)] => format!(" The default changed for 1 of them, in {place}. Yours stays:"),
        _ => format!(" The default changed for {count} of them. Yours stays:"),
    };
    head.push_str(&changed);
    let mut lines = vec![head];
    for (place, yours, new) in &merge.clashes {
        if count > 1 {
            lines.push(format!("In {place}:"));
        }
        lines.push(format!("  Yours:        {yours}"));
        lines.push(format!("  New default:  {new}"));
    }
    lines.extend(merge.new_settings);
    lines.extend(merge.removed_blocks);
    lines.extend(merge.removed_settings);
    lines.extend(merge.removed_lines);
    lines.extend(names);
    lines.extend(stays);
    let count = merge.replaced.len();
    if let [(place, ..)] = merge.replaced.as_slice() {
        lines.push(format!("1 change of yours is replaced, in {place}:"));
    } else if count > 1 {
        lines.push(format!("{count} changes of yours are replaced:"));
    }
    for (place, yours, now) in &merge.replaced {
        if count > 1 {
            lines.push(format!("In {place}:"));
        }
        lines.push(format!("  Yours:   {yours}"));
        lines.push(format!("  Now:     {now}"));
    }
    if count > 0 {
        let what = if count == 1 { "line is" } else { "lines are" };
        lines.push(format!(
            "The factory's {what} in use now. To see your old sheet: .codeumbrella/graph.yaml.before"
        ));
        if lost.is_empty() {
            lines.push("You do not have to do anything.".to_owned());
        }
    }
    lines.extend(lost);
    if !differ.is_empty() {
        let names = differ.join(", ");
        lines.push(format!(
            "These steps and lines differ from the default: {names}"
        ));
    }
    lines
}
