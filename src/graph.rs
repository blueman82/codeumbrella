//! The instruction sheet: the steps of the factory and the rules between them.

use crate::claude::INIT;
use anyhow::{Context, Result, bail, ensure};
use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, fs, path::Path};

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
}

/// The tool that does a worker step.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, clap::ValueEnum)]
#[serde(rename_all = "snake_case")]
pub enum Tool {
    /// The `claude` command.
    Claude,
    /// The `codex` command.
    Codex,
}

/// One step of the work.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct Step {
    /// The role of the worker. Its rules page is `roles/<role>.md`.
    pub role: Option<String>,
    /// Who does the step.
    #[serde(rename = "type")]
    pub kind: Kind,
    /// The commands of a command step. Each command is a list of words.
    pub run: Vec<Vec<String>>,
    /// The commands of a person step. If all are good, no question comes.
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
    /// The tool of a worker step. Without it, the tool of the run.
    pub tool: Option<Tool>,
    /// The model of the tool. Without it, the tool uses its default.
    pub model: Option<String>,
    /// How much the AI thinks. The tool knows the values.
    pub effort: Option<String>,
    /// `true`: the supervisor compares a good result of the worker with the
    /// exit codes of its marked test commands. Only for a worker step.
    pub exit_codes: bool,
}

/// The sheet line `inspector`: the worker that looks at each stop of a run.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Inspector {
    /// The role of the worker. Its rules page is `roles/<role>.md`.
    pub role: String,
    /// The model of the tool. Without it, the tool uses its default.
    pub model: Option<String>,
    /// How much the AI thinks. Without it, the tool uses its default.
    pub effort: Option<String>,
    /// How many times the inspector can start one run again.
    pub max_starts: u32,
    /// The cost of a run in dollars at which the inspector starts nothing.
    pub max_dollars: u32,
    /// The steps with a stop that always goes to the person.
    #[serde(default)]
    pub no_start: Vec<String>,
}

/// The full instruction sheet.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Graph {
    /// The name of the first step.
    pub start: String,
    /// The words of the STE checker command. Empty: the sheet has no `ste` line.
    #[serde(default)]
    pub ste: Vec<String>,
    /// The line `inspector`. `None`: no worker looks at a stop.
    #[serde(default)]
    pub inspector: Option<Inspector>,
    /// All the steps, by name.
    pub steps: BTreeMap<String, Step>,
}

impl Graph {
    /// Reads a sheet and checks it. `roles` is the folder with the rules pages.
    ///
    /// # Errors
    /// Gives an error if the file is not readable, is not a correct sheet, or
    /// does not obey the rules in [`Graph::check`].
    pub fn load(path: &Path, roles: &Path) -> Result<Self> {
        let text = fs::read_to_string(path)
            .with_context(|| format!("cannot read the sheet {}", path.display()))?;
        let graph: Self = yaml_serde::from_str(&text)
            .with_context(|| format!("the sheet {} has an error", path.display()))?;
        graph.check(roles)?;
        Ok(graph)
    }

    /// Finds errors in the sheet before the work starts.
    ///
    /// # Errors
    /// Gives an error for a step that does not exist, or a worker step with
    /// no rules page. A command step with no commands gives an error. So do a
    /// way back with no maximum, a maximum of 0 and a name that is a path.
    /// A fan part that is not a plain worker step gives an error. So do a bad
    /// `model` or `effort`, and a bad `skip_if` line. `tool`, `model`,
    /// `effort` and `exit_codes: true` give an error on a step that is not a
    /// worker step.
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
        self.step(&self.start).context("the start line")?;
        if let Some(line) = &self.inspector {
            let role = &line.role;
            ensure!(
                !is_path(role) && roles.join(format!("{role}.md")).is_file(),
                "the inspector line: there is no rules page for the role {role}. {INIT}"
            );
            for name in &line.no_start {
                self.step(name).context("the inspector line: no_start")?;
            }
            let fine = good_words([&line.model, &line.effort]);
            ensure!(fine, "the inspector line: a bad model or effort line");
        }
        let ste_words = !self.ste.iter().any(String::is_empty);
        ensure!(ste_words, "the ste line has an empty word");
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
                (Kind::Person | Kind::Command | Kind::Fan, Some(_)) => {
                    bail!("step {name}: only a worker step has a role")
                }
                _ => {}
            }
            let own = [&step.model, &step.effort];
            let set = step.tool.is_some() || step.exit_codes || own.iter().any(|o| o.is_some());
            ensure!(
                good_words(own) && !(set && step.kind != Kind::Worker),
                "step {name}: a bad tool, model, effort or exit_codes line"
            );
            if (step.kind == Kind::Command) == step.run.is_empty() {
                bail!("step {name}: a command step, and only a command step, has run lines");
            }
            ensure!(
                (step.kind == Kind::Fan) != step.fan.is_empty(),
                "step {name}: a fan step, and only a fan step, has a fan line"
            );
            ensure!(
                (step.kind == Kind::Person || step.skip_if.is_empty())
                    && !step.skip_if.iter().any(Vec::is_empty),
                "step {name}: only a person step has skip_if, and each command must have words"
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
            // A part of a fan only gives a result. The fan step has the paths.
            for part in &step.fan {
                let s = self.step(part).with_context(|| format!("step {name}"))?;
                let plain = s.kind == Kind::Worker && s.writes.is_empty() && s.max_tries.is_none();
                ensure!(
                    plain && s.next.is_none() && s.on_bad.is_none(),
                    "step {name}: the fan part {part} must be a worker step with no writes, next, on_bad or max_tries"
                );
            }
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

/// Tells if each set `model` or `effort` value is safe to give to a tool.
///
/// A good value is not empty and does not start with `-`, so the tool
/// cannot read it as a flag. Each character is an ASCII letter, a digit,
/// `.`, `-` or `_`.
fn good_words(values: [&Option<String>; 2]) -> bool {
    let safe = |c: char| c.is_ascii_alphanumeric() || ".-_".contains(c);
    let good = |v: &String| !v.is_empty() && !v.starts_with('-') && v.chars().all(safe);
    values.into_iter().flatten().all(good)
}

/// Tells if a name of a paper or a role is a path, not one folder or file name.
fn is_path(name: &str) -> bool {
    name.contains(['/', '\\']) || name.starts_with('.')
}
