{
  description = "Remove comments from Python, C, CSS, and Rust source files";

  inputs = {
    nixpkgs.url = "github:NixOS/nixpkgs/nixos-unstable";
  };

  outputs = { self, nixpkgs, ... }:
    let
      systems = [ "x86_64-linux" "aarch64-linux" "x86_64-darwin" "aarch64-darwin" ];
      forAllSystems = f: nixpkgs.lib.genAttrs systems (system: f system);
      cargo = (builtins.fromTOML (builtins.readFile ./Cargo.toml)).package;
      mkPackage = pkgs: pkgs.rustPlatform.buildRustPackage {
        pname = cargo.name;
        inherit (cargo) version;
        src = pkgs.lib.fileset.toSource {
          root = ./.;
          fileset = pkgs.lib.fileset.unions [
            ./Cargo.toml
            ./Cargo.lock
            ./LICENSE
            ./README.md
            ./src
            ./tests
          ];
        };
        cargoLock.lockFile = ./Cargo.lock;
        meta = {
          inherit (cargo) description;
          license = pkgs.lib.licenses.mit;
          mainProgram = "rmcm";
        };
      };
    in
    {
      packages = forAllSystems (system: {
        rmcm = mkPackage nixpkgs.legacyPackages.${system};
        default = self.packages.${system}.rmcm;
      });

      overlays.default = final: _prev: {
        rmcm = mkPackage final;
      };

      nixosModules.default = { ... }: {
        nixpkgs.overlays = [ self.overlays.default ];
      };

      apps = forAllSystems (system: {
        rmcm = {
          type = "app";
          program = "${self.packages.${system}.rmcm}/bin/rmcm";
        };
        default = self.apps.${system}.rmcm;
      });
    };
}
