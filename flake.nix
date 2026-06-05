{
  description = "ncdu-like TUI for Nix store derivation sizes";

  inputs = {
    nixpkgs.url = "github:NixOS/nixpkgs/nixpkgs-unstable";
    flake-utils.url = "github:numtide/flake-utils";
  };

  outputs = { self, nixpkgs, flake-utils }:
    flake-utils.lib.eachDefaultSystem (system:
      let
        pkgs = nixpkgs.legacyPackages.${system};
        src = pkgs.lib.cleanSourceWith {
          src = ./.;
          filter = path: _type:
            let
              root = toString ./.;
              rel = pkgs.lib.removePrefix (root + "/") (toString path);
            in
              rel == "Cargo.toml"
              || rel == "Cargo.lock"
              || rel == "src"
              || pkgs.lib.hasPrefix "src/" rel;
        };
      in {
        packages.default = pkgs.rustPlatform.buildRustPackage {
          pname = "nix-ncdu";
          version = "0.1.0";
          inherit src;
          cargoHash = "sha256-1aYOo4JwLGdN3Ox6Ztfv7AptEADUpk3hFH6EPo4rIZc=";
          nativeBuildInputs = [ pkgs.pkg-config ];
          buildInputs = [ pkgs.nix ];
          doCheck = false;
          meta = {
            description = "ncdu-like TUI for Nix store derivation sizes";
            license = pkgs.lib.licenses.mit;
            mainProgram = "nix-ncdu";
          };
        };

        apps.default = {
          type = "app";
          program = "${self.packages.${system}.default}/bin/nix-ncdu";
        };

        devShells.default = pkgs.mkShell {
          buildInputs = with pkgs; [ rustc cargo nix clippy rustfmt ];
        };
      });
}
