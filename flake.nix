{
  description = "Nethify — independent native Spotify client";

  inputs.nixpkgs.url = "github:NixOS/nixpkgs/nixos-unstable";

  outputs = { self, nixpkgs }:
    let
      systems = [ "x86_64-linux" ];
      forAllSystems = nixpkgs.lib.genAttrs systems;
      pkgsFor = system: nixpkgs.legacyPackages.${system};
      version = (builtins.fromTOML (builtins.readFile ./Cargo.toml)).workspace.package.version;

      nethifyFor = system:
        let
          pkgs = pkgsFor system;
          inherit (pkgs) lib;
          runtimeLibs = with pkgs; [
            alsa-lib
            fontconfig
            freetype
            libGL
            libX11
            libXcursor
            libXi
            libXinerama
            libXrandr
            libxkbcommon
            openssl
            vulkan-loader
            wayland
            zlib
            zstd
          ];
        in
        pkgs.rustPlatform.buildRustPackage {
          pname = "nethify";
          inherit version;
          src = self;

          cargoLock.lockFile = ./Cargo.lock;
          cargoBuildFlags = [ "--workspace" ];
          doCheck = false;
          # The build has no repository to ask.
          env.NETHIFY_COMMIT = self.shortRev or self.dirtyShortRev or "";

          nativeBuildInputs = with pkgs; [
            pkg-config
            makeWrapper
          ];
          buildInputs = with pkgs; [
            alsa-lib
            fontconfig
            freetype
            libGL
            libX11
            libxkbcommon
            openssl
            vulkan-loader
            wayland
            zlib
            zstd
          ];

          postInstall = ''
            install -Dm644 assets/nethify_logo.png \
              $out/share/icons/hicolor/512x512/apps/io.github.erbilen.Nethify.png
            install -Dm644 packaging/linux/io.github.erbilen.Nethify.desktop \
              $out/share/applications/io.github.erbilen.Nethify.desktop
            install -Dm644 packaging/linux/io.github.erbilen.Nethify.metainfo.xml \
              $out/share/metainfo/io.github.erbilen.Nethify.metainfo.xml

            ln -s Nethify $out/bin/Nethify
            wrapProgram $out/bin/Nethify \
              --prefix LD_LIBRARY_PATH : ${lib.makeLibraryPath runtimeLibs}
          '';

          meta = with lib; {
            description = "Independent native Spotify client with a Liquid Glass UI";
            homepage = "https://github.com/erbilen/nethify";
            license = with licenses; [ mit cc-by-nc-sa-40 ];
            platforms = platforms.linux;
            mainProgram = "Nethify";
          };
        };
    in
    {
      packages = forAllSystems (system:
        let nethify = nethifyFor system;
        in {
          default = nethify;
          inherit nethify;
        });

      apps = forAllSystems (system:
        let nethify = nethifyFor system;
        in {
          default = {
            type = "app";
            program = "${nethify}/bin/Nethify";
          };
        });

      devShells = forAllSystems (system:
        let
          pkgs = pkgsFor system;
          nethify = nethifyFor system;
        in {
          default = pkgs.mkShell {
            inputsFrom = [ nethify ];
          };
        });

      overlays.default = final: prev: {
        nethify = nethifyFor final.stdenv.hostPlatform.system;
      };
    };
}
