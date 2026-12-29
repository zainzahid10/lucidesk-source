# Contributing

Reports and pull requests are welcome, above all from computers I do not have: Windows 10, other graphics cards, more than two monitors, touch screens.

- For a bug: your Windows version (`winver`), graphics card, screen scaling, and what you did before it happened.
- Run `cargo clippy` and `cargo test` before a pull request. `test/live.ps1` uses the real program on your desktop.
- Only documented interfaces of Windows. No decompiled code, please.
- The assistant gets no command that deletes, sends or buys.

## Your first pull request

1. Fork the repository on GitHub and clone your fork.
2. `git switch -c my-change`
3. Change it, then run `cargo clippy --all-targets -- -D warnings` and `cargo test`.
4. Commit, push the branch to your fork, and open a pull request that says what changes for the person using it.

GitHub builds and tests every pull request. For something large, open an issue first, so that no work is lost.
