{ pkgs ? import <nixpkgs> {} }:

pkgs.mkShell {
  nativeBuildInputs = with pkgs; [
    pkg-config
    gobject-introspection
  ];

  buildInputs = with pkgs; [
    dbus
    openssl
    glib
    gtk3
    libsoup_3
    webkitgtk_4_1
    cairo
    pango
    gdk-pixbuf
    librsvg
    atk
    gtk-layer-shell
    libayatana-appindicator
    gsettings-desktop-schemas
    # WebKitGTK plays WebAudio through GStreamer; without these the notification sounds are silent.
    gst_all_1.gstreamer
    gst_all_1.gst-plugins-base
    gst_all_1.gst-plugins-good
  ];

  LD_LIBRARY_PATH = pkgs.lib.makeLibraryPath [ pkgs.libayatana-appindicator ];

  shellHook = ''
    export GIO_MODULE_DIR="${pkgs.glib-networking}/lib/gio/modules/"
    # Without the schemas GDK reports screen resolution -1 and WebKit pages lay out at 0x0.
    export XDG_DATA_DIRS="${pkgs.gsettings-desktop-schemas}/share/gsettings-schemas/${pkgs.gsettings-desktop-schemas.name}:${pkgs.gtk3}/share/gsettings-schemas/${pkgs.gtk3.name}:$XDG_DATA_DIRS"
  '';
}
