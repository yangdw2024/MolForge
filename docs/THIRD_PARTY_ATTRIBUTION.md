# Third-Party Attribution

MolForge Studio is licensed under the **Apache License 2.0** (see [`../LICENSE`](../LICENSE)).

## Bundled / Runtime Open-Source Components

| Component | License | Role in MolForge Studio |
| --- | --- | --- |
| React 19 & React DOM | MIT | Desktop workbench UI |
| Vite / Vitest | MIT | Frontend bundling and contract/unit tests |
| Electron 35 | MIT | Cross-platform desktop shell & IPC sandbox |
| Tailwind CSS v4 | MIT | Utility styling & CSS-variable theme overrides |
| Lucide React | ISC | Vector UI iconography |
| KaTeX | MIT | Offline LaTeX/mathematical formula rendering |
| Zustand | MIT | Frontend workspace state management |
| `serde` / `serde_json` / `thiserror` | MIT / Apache-2.0 | Rust serialization and error handling |
| `tiny_http` | MIT / Apache-2.0 | Lightweight local loopback HTTP gateway |
| `encoding_rs` | Apache-2.0 / MIT | UTF-16LE/BE, UTF-8, and GB18030/GBK text decoding |
| `sha2` / `base64` / `zip` | MIT / Apache-2.0 | Provenance checksums and archive packaging |

## Optional External Scientific Software (User-Installed Only)

MolForge Studio **does not redistribute** any third-party proprietary or GPL scientific executables. When detected on `PATH` or configured explicitly by the user, MolForge orchestrates them in isolated working directories:

- **Multiwfn** (Tian Lu, Sobereva) — electronic wavefunction & weak-interaction analysis (`WFN-01/06/08/12`)
- **Gaussian 09/16**, **ORCA 5/6**, **GFN2-xTB**, **REST**, **GROMACS**, **VMD**, **OpenBabel** — external quantum chemistry, MD, and visualization tools
- **CalChem** (optional Rust feature `--features calchem`) — pure-Rust HF/DFT solver
