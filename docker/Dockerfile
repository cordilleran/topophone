# The build and test container: the pinned Rust toolchain, the wasm tools, Firefox and geckodriver.
# docker build -t topophone-build docker/
# docker run --rm -it --user "$(id -u):$(id -g)" -e HOME=/tmp -v "$PWD:/src" -w /src topophone-build bash
FROM rust:1.99-bookworm
ARG GECKO=0.37.1
ARG GECKO_SHA=e815130ea95983e162ae91843b48d3a3ce991735635fce83a647afde21e09f7e
RUN apt-get update && apt-get install -y --no-install-recommends \
      pkg-config firefox-esr clang lld ca-certificates python3 \
    && rm -rf /var/lib/apt/lists/*
RUN curl -fsSL -o /tmp/g.tgz https://github.com/mozilla/geckodriver/releases/download/v${GECKO}/geckodriver-v${GECKO}-linux64.tar.gz \
    && echo "${GECKO_SHA}  /tmp/g.tgz" | sha256sum -c - && tar -xzf /tmp/g.tgz -C /usr/local/bin && rm /tmp/g.tgz
# Debian's binaryen is too old for current Rust wasm output: use the pinned upstream release.
ARG BINARYEN=133
ARG BINARYEN_SHA=2dc9c7813f5375db93d96ead4b78222fcc3e2677bbb832297af4797782a37489
RUN curl -fsSL -o /tmp/b.tgz https://github.com/WebAssembly/binaryen/releases/download/version_${BINARYEN}/binaryen-version_${BINARYEN}-x86_64-linux.tar.gz \
    && echo "${BINARYEN_SHA}  /tmp/b.tgz" | sha256sum -c - && tar -xzf /tmp/b.tgz -C /opt \
    && ln -s /opt/binaryen-version_${BINARYEN}/bin/wasm-opt /usr/local/bin/wasm-opt && rm /tmp/b.tgz
RUN rustup target add wasm32-unknown-unknown && rustup component add clippy rustfmt
ENV CARGO_INSTALL_ROOT=/opt/cargo-tools PATH=/opt/cargo-tools/bin:$PATH
RUN cargo install --locked wasm-bindgen-cli@0.2.129 cargo-deny@0.22.2 cargo-audit@0.23.0 \
    && rm -rf /usr/local/cargo/registry /usr/local/cargo/git
