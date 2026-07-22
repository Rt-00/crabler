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
            stdenv.cc.cc.lib
            zlib
            podman
            podman-compose
          ];

          shellHook = ''
            export DATABASE_URL="postgres://crabler:crabler@localhost:5433/crabler"
            export RUST_LOG="crabler=debug,info"

            # remove o rustup shim do PATH para não sobrepor o toolchain do Nix
            export PATH=$(echo "$PATH" | tr ':' '\n' | grep -v '\.cargo/bin' | grep -v '\.rustup' | paste -sd ':')
            export PATH="${rustToolchain}/bin:$PATH"

            export LD_LIBRARY_PATH="${pkgs.lib.makeLibraryPath [ pkgs.stdenv.cc.cc.lib pkgs.zlib pkgs.openssl ]}:$LD_LIBRARY_PATH"
            export RUST_SRC_PATH="${rustToolchain}/lib/rustlib/src/rust/library"
            echo "crabler dev shell — rust $(rustc --version | cut -d' ' -f2), python $(python --version | cut -d' ' -f2)"
          '';
        };
      });
}
