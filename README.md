# Manyhands

Manyhands is a local-first, Git-backed project management and documentation
tool. It keeps Markdown-backed tickets, managed documents, and their
collaboration history in repositories that users already control.

![The Manyhands desktop app: a repository's documents, an open PRD, the ticket list and the activity feed](brand/manyhands.png)

The project provides a Rust desktop application and a headless CLI. Development
is guided by the approved product and architecture documents linked below.

## Development

Manyhands uses [Devenv](https://devenv.sh/) to provide its Rust toolchain and
native desktop dependencies. Run Rust commands through Devenv. The static
gates and the end-to-end journeys are what CI runs on every push:

```sh
devenv shell -- cargo check --all-features --locked
devenv shell -- cargo fmt --check
devenv shell -- cargo clippy --all-targets --all-features --locked -- -D warnings
devenv shell -- sh scripts/check-toolchain.sh
devenv shell -- sh scripts/check-cli-no-gpui.sh
devenv shell -- cargo test --locked --test e2e
```

For the tests of the code you changed, see "The area's own tests" in
[AGENTS.md](AGENTS.md). The whole suite runs nightly in CI.

The package exposes two binaries:

```sh
# Headless CLI smoke test
devenv shell -- cargo run --locked --bin manyhands-cli

# Desktop smoke test; requires an active desktop display.
devenv shell -- cargo run --locked --features desktop --bin manyhands
```

The desktop application targets Windows, macOS, and Linux. Linux desktop use
requires a Wayland session.

## Releases

The [Release workflow](.github/workflows/release.yml) is invoked manually
from `main` with an existing, merged version tag. It builds the CLI and
desktop for Linux x86_64/ARM64, Windows x86_64, and macOS Apple Silicon,
packages their documentation and licences, and assembles a draft GitHub
Release with checksums. Publication is manual. See the
[release guide](packaging/README.md) for tag/version requirements, signing
setup, runtime support, and recovery.

### Linux Nix packages

The root flake builds from source for Linux x86_64 and ARM64. From a checkout
containing the flake:

```sh
nix run .#manyhands-cli -- --help # featureless, headless CLI
nix build .#default             # desktop plus a separately built CLI
nix run .                      # desktop; needs Wayland and host graphics drivers
```

See the [Nix guide](packaging/nix/README.md) for tag-pinned installation, NixOS/Home
Manager selection, installed licences/source disclosures, and runtime checks.
`v0.1.6` predates the flake; remote installation needs a later published tag
containing it. Devenv remains the development environment.

## Agent skills

The [`skills/`](skills/README.md) directory holds Agent Skills that teach an AI coding agent (Claude Code, Codex and similar) to use `manyhands-cli`: setting up keys and repositories, working with tickets, documents and comments, sharing, and recovery. Release archives ship it too. The [skills README](skills/README.md) lists the skills and explains how to install the whole set.

## Repository Layout

- `src/lib.rs`: domain logic shared by the desktop and CLI front ends.
- `src/main.rs`: desktop application entry point.
- `src/bin/manyhands-cli.rs`: headless CLI entry point.
- `docs/`: charter, product requirements, RFCs, Waves, and Cycles.
- `.github/`: CI workflow and contributor guidance.

## Project Documents

- [Project charter](docs/charter.md)
- [MVP/Dogfood PRD](docs/PRD/mvp.md)
- [MVP architecture RFC](docs/RFC/mvp-rfc.md)

## Contributing

Contributions are welcome. Please read the
[contribution guide](.github/CONTRIBUTING.md) before starting work.

## License

Manyhands is licensed under the [MIT License](LICENSE).
Bundled [IBM Plex Sans fonts](assets/fonts/README.md) retain their SIL Open
Font License. Release packages include dependency and asset disclosures;
see [release packaging](packaging/README.md) for the release process and
licence-generation tooling.
