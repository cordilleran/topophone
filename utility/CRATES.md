# Crate watch

Rust ports of methods the utility does in Python, noted as they appear. A port is adopted only through a third-party code review and only when a comparison with the Python method it would replace agrees.

| Crate | What it offers | Status |
|---|---|---|
| `faer` | dense linear algebra: `self_adjoint_eigen`, `svd`, `thin_svd`; no randomized or truncated SVD and no PCA in its documentation (read 2026-12-02) | not used. The components fitter uses numpy's LAPACK. Worth reading for its design choices (blocking, parallelism, how it keeps results stable across thread counts) before any Rust fitter is written |
