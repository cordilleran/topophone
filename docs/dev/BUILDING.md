# Building

You need about 5 GB of disk with the container, or 2 GB without it, and a network connection for the first `cargo fetch`. After that, every build and test runs offline.

## With the container (recommended)

The container has the pinned tools: Rust 1.99, the `wasm32-unknown-unknown` target, wasm-bindgen-cli 0.2.129, wasm-opt (binaryen 133), Firefox ESR and geckodriver 0.37.1.

```sh
docker build -t topophone-build docker/
docker run --rm -it --user "$(id -u):$(id -g)" -e HOME=/tmp -v "$PWD:/src" -w /src topophone-build bash
```

Then, inside the container:

```sh
cargo fetch --locked                 # once; needs the network
bash scripts/build_web.sh            # the page: web/pkg/ and web/data/
bash scripts/check_workbench.sh      # the workbench gates
```

Then serve the page from your own machine (outside the container), with any Python 3:

```sh
python3 -I scripts/bench.py --dir web --port 8841 --bind 127.0.0.1
```

Open `http://127.0.0.1:8841/studio.html`. The bench never binds every interface (`0.0.0.0`). It refuses that address.

## Without the container

Install the same versions, with a C compiler and linker:

```sh
rustup toolchain install 1.99
rustup target add wasm32-unknown-unknown
rustup component add clippy rustfmt
cargo install --locked wasm-bindgen-cli@0.2.129
# wasm-opt: binaryen version 133 from https://github.com/WebAssembly/binaryen/releases
cargo fetch --locked
bash scripts/build_web.sh
python3 -I scripts/bench.py --dir web --port 8841 --bind 127.0.0.1
```

The page tests also need Firefox and geckodriver on the `PATH`.

`wasm-bindgen-cli` must match the `wasm-bindgen` version in `Cargo.lock` exactly (0.2.129). If they differ, the build stops with a schema mismatch.

## Where output goes

| Output | Path | Committed? |
|---|---|---|
| Rust build | `target/` (or `$CARGO_TARGET_DIR`) | no |
| The page's wasm | `web/pkg/` | no |
| The page's inputs and CLI scores | `web/data/` (the generated files) | no |
| Scratch for the gates | `out/` (or `$SG_WORK`) | no |

## What does not build from this repository

Engine A, the offline WAV render (`scripts/render_a.py`), uses a sampler that is not in this repository. The page and the roll do not need it. `scripts/README.md` says which scripts need outside data.
