{ pkgs, lib, config, inputs, ... }:

{
  # https://devenv.sh/basics/
  env.GREET = "devenv";
  env.MANYHANDS_REQUIRE_SANDBOX = "1";
  # rustc's own LLVM tools, so they follow rustc when nixpkgs moves and stay
  # off PATH; scripts/check-toolchain.sh checks their major version.
  env.LLVM_COV = "${pkgs.rustc.llvmPackages.llvm}/bin/llvm-cov";
  env.LLVM_PROFDATA = "${pkgs.rustc.llvmPackages.llvm}/bin/llvm-profdata";
  env.LD_LIBRARY_PATH = lib.makeLibraryPath (with pkgs; [
    wayland
    vulkan-loader
    libxcb
    libxkbcommon
    atk
    fontconfig
    glib
    gtk3
    openssl
  ]);

  # https://devenv.sh/packages/
  packages = with pkgs; [
    git
    pkg-config
    python3
    openssl
    clang
    wayland
    vulkan-headers
    vulkan-loader
    libxcb
    libxkbcommon
    atk
    fontconfig
    glib
    gtk3
    gh
    # The regression suite's runner (AGENTS.md); the workflows install the
    # same version.
    cargo-nextest
    # The coverage command's runner (scripts/coverage/); it reads rustc's own
    # LLVM tools through LLVM_COV and LLVM_PROFDATA below.
    cargo-llvm-cov
    bubblewrap
    passt
    iproute2
    sprite
    codex
    pi-coding-agent
    inputs.nixpkgs-unstable.legacyPackages.${pkgs.stdenv.system}.claude-code
  ] ++ lib.optionals pkgs.stdenv.isLinux [
    # The pinned Manyhands build this project's factory runs (devenv.yaml);
    # the flake builds only for Linux.
    inputs.manyhands.packages.${pkgs.stdenv.system}.manyhands-cli
  ];

  # https://devenv.sh/languages/
  languages.rust.enable = true;

  # https://devenv.sh/processes/
  # processes.dev.exec = "${lib.getExe pkgs.watchexec} -n -- ls -la";

  # https://devenv.sh/services/
  # services.postgres.enable = true;

  # https://devenv.sh/scripts/
  scripts.hello.exec = ''
    echo hello from $GREET
  '';

  # https://devenv.sh/basics/
  enterShell = ''
    hello         # Run scripts directly
    git --version # Use packages
  '';

  # https://devenv.sh/tasks/
  # tasks = {
  #   "myproj:setup".exec = "mytool build";
  #   "devenv:enterShell".after = [ "myproj:setup" ];
  # };

  # https://devenv.sh/tests/
  enterTest = ''
    echo "Running tests"
    git --version | grep --color=auto "${pkgs.git.version}"
  '';

  # https://devenv.sh/git-hooks/
  # git-hooks.hooks.shellcheck.enable = true;

  # See full reference at https://devenv.sh/reference/options/
}
