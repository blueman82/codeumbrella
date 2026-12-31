# Rust: good practice for a reader of a change

This page follows the Rust API Guidelines, the Rust Style Guide, the Rust book, the standard library docs and Clippy.

Use it only after the rules of `AGENTS.md` and `CLAUDE.md` of the project.

The layout tool and the linter of the project check layout and names, so this page has none of that.

## Run the tests

When you run all tests, use these parts from the start, and do not try one full run first. One run of `cargo test` can use more than 20 minutes. In a project with no `.codeumbrella/test-cover`, or with no `full_tests`, a full run that stops makes the step bad.

The parts are:

- First run `cargo test --test`, with no name after it. It prints the list `Available test targets:`. Its bad exit code is usual.
- Use only names from that list. A different name gives an error and the exit code 101, as a bad test does.
- For each test target, one part: `cargo test --test <name>`. For a file in `tests/`, the name has no `.rs`. For a folder in `tests/` with a `main.rs`, the name is the name of the folder.
- One part for the library and the commands: `cargo test --lib --bins`.
- One part for the example targets, if the project has them: `cargo test --examples`.
- One part for the examples in the docs: `cargo test --doc`.
- A project with no library has no `--lib` and no `--doc`.

Add the other words of the test command, such as `--offline`, to each part.

The builder and the simplifier select the targets that a change can break. The checker runs all targets. Select with these facts:

- A changed file in `tests/<name>/`, or a changed file `tests/<name>.rs`, selects the target `<name>`.
- A changed test file that many targets use selects each of these targets. An example is `tests/common/mod.rs`.
- A changed file in `src/` selects `--lib --bins`. It also selects each target that uses the changed code or starts the built command for it.
- A file that `src/` reads with `include_str!` also counts as code of `src/`.
- A changed code example in a description selects `--doc`.
- A test can read a file by its path. So look in `tests/` for the name and the folder of each changed file.
- A test that reads all files of a folder counts for each changed file of that folder.
- A change of `Cargo.toml`, `Cargo.lock`, `build.rs` or the Rust version selects all targets.
- The builder and the simplifier do not run all targets then. Rule 13 of the builder and rule 6 of the simplifier tell what they run.
- A changed document that no test reads selects no target.

To run only some tests, add a part of the test name: `cargo test --test <name> <part of the name>`. To build and run no test: `cargo test --no-run`.

Give a long command a time value. The maximum for a Claude worker is 1200000 milliseconds.

## Write the code like this

- Give back a `Result` for a fault that usual use can cause, such as a bad file. Use `panic!` only when the caller broke the contract of the function.
- Send errors up with `?`. Add a `From` impl so that `?` converts the cause into the error type of the function.
- Give the error type a name of its own, with `Error`, `Display`, `Send` and `Sync`. Do not use `()` as an error type.
- Use `expect` only for a value that the code itself guarantees, such as a constant. The message says why the value should be `Ok`.
- Make bad input not possible with a type. Use a newtype for a value with a rule, and an enum for a `bool` argument.
- Check arguments at the border of a module. Use `debug_assert!` for a check that costs much.
- Keep the fields of a struct private when the struct holds a rule. Check the rule in the constructor.
- Own the value when the function stores the value. Borrow when it only reads, so the caller keeps the value and clones nothing.
- Use `From` and `TryFrom` for conversions, not a hand-written `Into`. Use `TryFrom` to narrow a number, not `as`.
- Use `checked_add` and the methods like it for numbers that come from a file, a user or a network. Plain `+` panics on overflow in a debug build.
- Cut a `str` with `get(a..b)` when the offsets come from data. A cut like `&s[a..b]` panics in the middle of a multi-byte character.
- Hold a `MutexGuard` for the shortest scope. Drop it before a slow call, a `join` or a second lock.
- Move data into a thread with a `move` closure. Share it with `Arc`. Keep the `JoinHandle` and `join` it.
- Deal with a poisoned lock on purpose. Use `unwrap` to stop, or use `into_inner` to go on.
- Name a method `as_` only if it costs nothing. Use `to_` for a method that does work, and `into_` for one that owns its input.
- Keep each `unsafe` block small, with a `// SAFETY:` comment that tells why the rules hold. Put it in a safe function that no caller can misuse.
- Write `Drop` code that cannot panic and does not block. Offer a `close` method that gives back a `Result`.
- Write a test with a `Result` result when its body uses `?`.
- Give each public item a `///` description. Start it with a summary of one line, then an empty line.
- Write the summary in the third person, for example "Returns", not "Return".
- Add a part `# Errors` for a function that gives back a `Result`. Add a part `# Panics` for a function that can panic.
- Add a part `# Safety` to each public `unsafe` function. It lists what the caller must keep correct.
- Add a part `# Examples`, with the plural heading. Use `?` in the example, not `unwrap`.
- Put code names in backticks.
- Use `///` for an item and `//!` only for a module or a crate. Use line comments, not block comments.

## A break

### Errors

- `unwrap` or `expect` that is not in a test, on data from a file, a user or a network. Tests may use them.
- A `panic!` for a fault that usual use causes, such as malformed data.
- `let _ = call()` on a `Result` drops the error. So does `map_err(|_| ...)`, which drops the cause.
- An error type of `()`, or a custom error type with no `Error` impl.
- `expect` with a message that does not say why the value should be there.
- `unwrap_or(f())` where `f` costs time or has an effect. `f()` runs also when the value is `Ok`. Use `unwrap_or_else`.

### Things that stay open

- A `MutexGuard` held across a slow call or a `join`. Other threads wait for it.
- A second `lock` of the same mutex in the same thread. It can panic or hang.
- A spawned thread with no `join`. The code stops it when `main` ends.
- A `Drop` impl that can panic. A panic during a panic stops the code.

### Work at the same time

- A `RefCell` borrowed with `borrow_mut` while a second borrow lives. It panics at run time. Use `try_borrow_mut` when the code cannot show it is safe.

### Types and borders

- An `as` cast between number types. It cuts high bits, changes the sign, and turns `NaN` into `0` for a float.
- Plain `+`, `-` or `*` on numbers from data. The code panics in a debug build.
- A `/` or `%` of the smallest signed integer by `-1`. It panics also when overflow checks are off.
- `&s[a..b]` or `v[i]` with an index from data. Use `get`.
- Two units, such as miles and kilometres, in the same `f64` type with no newtype.
- A public field on a struct that holds a rule. A caller can break the rule.
- A `.clone()` of an argument in a function that could own it.
- An `unsafe` block with no `// SAFETY:` comment, or larger than the one operation that needs it.
- A safe function with `unsafe` in it that a safe caller can use to cause undefined behavior.
- `unsafe` code that trusts a safe trait impl, such as `Ord`, for memory safety.

### Tests

- `#[should_panic]` with no `expected` text. The test succeeds on each panic.
- A test that gives back `Result` and tries to check an `Err` with `?`. Use `assert!(x.is_err())`.

### Usual faults

- `dbg!` left in the change.
- A doc example that uses `unwrap`.
- An `as_` method that allocates or copies.

### Comments

- A public function that gives back a `Result` has no part `# Errors`.
- A public `unsafe` function has no part `# Safety`.
- An example in a description calls `unwrap` where `?` can work.
- A description uses `/* */` or `/** */`.
- A description comes after an attribute. A `//!` comment is on an item that is not a module or a crate.
