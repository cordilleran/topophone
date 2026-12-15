# Contributing

Thank you for looking. Please read this first, so we both know what to expect.

## What to expect

- Topophone has one maintainer, working in spare time. There is no promise of a response time.
- Issues are welcome: bugs, questions, and what you made with it.
- A large change starts as an issue, so we can agree on it before you write the code.
- The roadmap is only intent.

## Before you open a pull request

1. Read `AGENTS.md` (the map, the commands, the rules) and `CONSTRAINTS.md` (the checks).
2. Run the gates and paste their last lines in the pull request:
   - `cargo fmt --all --check`, `cargo clippy --offline --locked --all-targets -- -D warnings`, `cargo test --offline --locked`
   - `bash scripts/check_workbench.sh` and `python3 -I scripts/check_page_neutral.py --selftest`
   - for a change to `web/`: `bash scripts/build_web.sh`, then `bash scripts/check.sh full`. The page checks need Firefox and geckodriver and run locally, not in CI.
3. Change the docs in the same commit as the code they describe, and add a line to `CHANGELOG.md`.
4. If the change affects sound, say who listened, on what device and browser. "Not listened to" is an honest answer.
5. If an AI assistant helped, say so in one line. That is normal here.

## Data and packs

A new pack needs open data with a licence that allows redistribution, a row in `DATA-LICENSES.md`, and a script in `scripts/` that makes the source file from the public data. Use the pack proposal issue template.

## Licence of contributions

Contributions are licensed under the project's licences: Apache-2.0 for code, CC BY 4.0 for documentation. There is no contributor agreement to sign.

## Releases (for the maintainer)

1. All gates pass, `CHANGELOG.md` has the release section, and the workspace version in `Cargo.toml` is bumped.
2. `bash scripts/check.sh release` passes, and the changelog says what was listened to. Its accessibility step pins Playwright; set `SG_PLAYWRIGHT` to the version whose browsers you have installed.

Everyone who takes part follows the [code of conduct](CODE_OF_CONDUCT.md).
