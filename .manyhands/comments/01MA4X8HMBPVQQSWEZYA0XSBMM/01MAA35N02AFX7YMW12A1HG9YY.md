---
id: 01MAA35N02AFX7YMW12A1HG9YY
item_id: 01MA4X8HMBPVQQSWEZYA0XSBMM
created_at: 2026-12-20T16:04:55.092488254Z
created_by: Vince Hodges <vince@imbas.ca>
manyhands_managed: true
manyhands_kind: comment
---
Task 1 done (2026-12-20, `019e0c70`): Devenv gains `cargo-llvm-cov` 0.9.0, with `LLVM_COV` and `LLVM_PROFDATA` naming rustc's own LLVM 21.1.8 tools (`pkgs.rustc.llvmPackages.llvm`), and `scripts/check-toolchain.sh` fails when those tools' LLVM major differs from rustc's (checked by hand with LLVM 19: "llvm-cov is LLVM 19 but rustc is built with LLVM 21"), and checks nothing more when `LLVM_COV` is unset, as in the workflows. Nothing was built; `devenv.lock` is unchanged.

Task review: approved, two Minor findings parked for the final fix wave. Correction C-1 in the ledger: the negative check's `nix build` needs `#llvmPackages_19.llvm^out`. Next: Task 2, the time watch and the nightly's timeout.