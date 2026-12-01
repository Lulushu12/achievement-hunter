{
  lib,
  rustPlatform,
  cargo-tauri,
  fetchPnpmDeps,
  pnpmConfigHook,
  pnpm_10,
  nodejs,
  pkg-config,
  wrapGAppsHook3,
  glib-networking,
  openssl,
  aws-lc,
  sqlite,
  webkitgtk_4_1,
  gtk3,
  libsoup_3,
  gtk-layer-shell,
  libayatana-appindicator,
  dbus,
  gsettings-desktop-schemas,
  gst_all_1,
  xdg-utils,
}:

let
  root = ../.;
  fs = lib.fileset;
in
rustPlatform.buildRustPackage (finalAttrs: {
  pname = "achievement-hunter";
  version = "0.1.0";

  src = fs.toSource {
    inherit root;
    fileset = fs.unions [
      ../package.json
      ../pnpm-lock.yaml
      ../pnpm-workspace.yaml
      ../index.html
      ../overlay.html
      ../vite.config.ts
      ../svelte.config.js
      ../tsconfig.json
      ../src
      ../src-tauri/src
      ../src-tauri/build.rs
      ../src-tauri/Cargo.toml
      ../src-tauri/Cargo.lock
      ../src-tauri/tauri.conf.json
      ../src-tauri/capabilities
      ../src-tauri/icons
      ../achievements
      ../rules
    ];
  };

  cargoRoot = "src-tauri";
  buildAndTestSubdir = finalAttrs.cargoRoot;
  cargoLock.lockFile = ../src-tauri/Cargo.lock;

  pnpmDeps = fetchPnpmDeps {
    inherit (finalAttrs) pname version src;
    pnpm = pnpm_10;
    fetcherVersion = 3;
    hash = "sha256-LlhR5GOCrLjW3BAAYsRsqOdhZsz5zpLbcz920o24BDo=";
  };

  nativeBuildInputs = [
    cargo-tauri.hook
    nodejs
    pnpmConfigHook
    pnpm_10
    pkg-config
    wrapGAppsHook3
  ];

  buildInputs = [
    glib-networking
    openssl
    # newer nixpkgs makes aws-lc-sys (rustls crypto) and libsqlite3-sys link system libraries
    aws-lc
    sqlite
    webkitgtk_4_1
    gtk3
    libsoup_3
    gtk-layer-shell
    libayatana-appindicator
    dbus
    gsettings-desktop-schemas
    gst_all_1.gstreamer
    gst_all_1.gst-plugins-base
    gst_all_1.gst-plugins-good
  ];

  # Unit tests read live Steam/Wine files and hit the network.
  doCheck = false;

  postInstall = ''
    mkdir -p $out/share/achievement-hunter
    cp -r ${finalAttrs.src}/achievements ${finalAttrs.src}/rules $out/share/achievement-hunter/
  '';

  preFixup = ''
    gappsWrapperArgs+=(
      # The tray icon library is dlopen'ed at runtime.
      --prefix LD_LIBRARY_PATH : ${lib.makeLibraryPath [ libayatana-appindicator ]}
      --prefix PATH : ${lib.makeBinPath [ xdg-utils ]}
    )
  '';

  meta = {
    description = "Local achievement library with in-game notifications for offline games";
    mainProgram = "achievement-hunter";
    platforms = lib.platforms.linux;
  };
})
