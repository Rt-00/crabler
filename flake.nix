{
  description = "crabler — crates.io crawling and static analysis pipeline";

  inputs = {
    nixpkgs.url = "github:NixOS/nixpkgs/nixos-unstable";
    rust-overlay.url = "github:oxalica/rust-overlay";
    flake-utils.url = "github:numtide/flake-utils";
  };

  outputs = { self, nixpkgs, rust-overlay, flake-utils }:
    flake-utils.lib.eachDefaultSystem (system:
      let
        overlays = [ (import rust-overlay) ];
        pkgs = import nixpkgs { inherit system overlays; };

        rustToolchain = pkgs.rust-bin.stable.latest.default.override {
          extensions = [ "rust-src" "rust-analyzer" "clippy" "rustfmt" ];
        };

        python = pkgs.python312;
      in
      {
        devShells.default = pkgs.mkShell {
          buildInputs = with pkgs; [
            rustToolchain
            python
            uv
            postgresql_16
            sqlx-cli
            pkg-config
            openssl
            podman
            podman-compose
          ];

          shellHook = ''
            export DATABASE_URL="postgres://crabler:crabler@localhost:5433/crabler"
            export RUST_LOG="crabler=debug,info"
            echo "crabler dev shell — rust $(rustc --version | cut -d' ' -f2), python $(python --version | cut -d' ' -f2)"
          '';
        };
      });
}