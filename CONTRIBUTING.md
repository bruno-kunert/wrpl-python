# Contributing

- Decoding belongs in [wrpl](https://github.com/bruno-kunert/wrpl) and the meaning of values in [wrpl-reconstruct](https://github.com/bruno-kunert/wrpl-reconstruct). This package only gives their results to Python.
- What is not known is `None` or an exception with a reason, never 0, `False` or empty.
- Do not contribute recordings, identifying values, game assets or decompiled code. Tests use the [synthetic recordings](tests/data/README.md).

## Checks

They need Rust 1.100.1, whose notices are in `licenses/`:

```
python -m venv .venv && . .venv/bin/activate
python -m pip install --upgrade pip
pip install --group dev
export RUSTUP_TOOLCHAIN=1.100.1
maturin develop --release
pytest

cargo fmt --check && cargo clippy --locked --all-targets -- -D warnings && cargo test --locked
cargo +1.89.0 check --locked --all-targets
ruff check . && ruff format --check . && mypy python tests examples tools
(cd python && python -m mypy.stubtest --ignore-disjoint-bases --allowlist ../tests/stubtest-allowlist.txt wrpl)
python tools/licenses.py --check
```

After a change of `Cargo.lock` or the version of Rust, run `python tools/licenses.py`.

The [workflows](.github/workflows) build the wheels and the source distribution and test them on Linux and Windows. A tag builds the files of a release from a commit whose CI passed. It publishes nothing. `publish.yml` uploads these files to PyPI without building them again. It is started by hand and waits for an approval.
