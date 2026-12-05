# Contributing

## Tests

```sh
cargo test
```

`tests/oracle/cases.txt` holds one equation per line, with its dollar signs. After adding equations, regenerate the expected output with Typst 0.15.1 on the path:

```sh
scripts/oracle.sh --prune
```

`--prune` moves equations that Typst rejects to `rejected.txt` and equations for which Typst writes HTML into the equation to `unsupported.txt`. Equations that are valid in Typst and not implemented go to `gaps.txt` by hand. CI runs the script without `--prune` and fails if the stored output changes.

## Commits and releases

Commit subjects follow Conventional Commits: `feat: ...`, `fix: ...`, `docs: ...`, `test: ...`, `ci: ...`, `chore: ...`, `refactor: ...`, `perf: ...`.

When CI passes on `main`, the Auto release workflow reads the subjects since the last tag. `feat` raises the minor version, `fix`, `perf`, `refactor`, `docs` and `revert` raise the patch version, and the others release nothing. The workflow writes the version commit and the changelog, tags it once its CI passes, and publishes to crates.io. A breaking change needs a run of the workflow by hand with `major` checked.
