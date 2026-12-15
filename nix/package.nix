# Nix derivation for the two Verdant binaries.
#
# The root flake calls this file. Build it with `nix build` and open a
# development shell with `nix develop`.

{
  lib,
  rustPlatform,
  stdenv,
  pkgs,
}:

rustPlatform.buildRustPackage {
  pname = "verdant";
  version = (lib.importTOML ../Cargo.toml).workspace.package.version;

  # Keep the source copy small and free of private design notes. `target/` holds
  # multi-gigabyte build output; `docs/` and `spikes/` are intentionally not published.
  src = lib.cleanSourceWith {
    src = ../.;
    filter =
      path: _type:
      let
        name = baseNameOf path;
      in
      !(builtins.elem name [
        ".git"
        "DESIGN.md"
        "IDEA.md"
        "SPIKE_UI.md"
        "docs"
        "result"
        "spikes"
        "target"
      ]);
  };

  cargoLock.lockFile = ../Cargo.lock;
  cargoBuildFlags = [ "--workspace" ];

  # Keep SQLite bundled, as selected by rusqlite's `bundled` feature.
  # Nixpkgs otherwise forces libsqlite3-sys to use the system library.
  dontCargoUseSystemLibs = true;

  nativeBuildInputs = with pkgs; [
    pkg-config
    sqlite
    libxkbcommon
    wayland
    libx11
    libxcb
    libxcursor
    libxrandr
    libxi
    mesa
  ];

  # The suite is headless. If a distribution cannot run it in the sandbox, set
  # this to false and run `cargo test --workspace` in the dev shell instead.
  doCheck = true;

  installPhase = ''
    runHook preInstall

    install -Dm755 target/${stdenv.hostPlatform.rust.cargoShortTarget}/release/verdant $out/bin/verdant
    install -Dm755 target/${stdenv.hostPlatform.rust.cargoShortTarget}/release/verdant-cli $out/bin/verdant-cli

    install -Dm644 crates/verdant/assets/verdant.desktop \
      $out/share/applications/verdant.desktop
    install -Dm644 crates/verdant/assets/verdant.svg \
      $out/share/icons/hicolor/scalable/apps/verdant.svg

    install -Dm644 README.md $out/share/doc/verdant/README.md
    install -Dm644 LICENSE-MIT $out/share/doc/verdant/LICENSE-MIT
    install -Dm644 LICENSE-APACHE $out/share/doc/verdant/LICENSE-APACHE

    runHook postInstall
  '';

  meta = {
    description = "A calm, local-first time-block planner";
    longDescription = ''
      Plan three lanes of work on one timeline, record what actually happened,
      and close the day deliberately. The weekly garden and the local guardian
      grow from the same event log; nothing leaves the machine.
    '';
    license = with lib.licenses; [
      mit
      asl20
    ];
    mainProgram = "verdant";
    platforms = lib.platforms.linux;
  };
}
