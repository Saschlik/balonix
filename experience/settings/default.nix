{ lib, stdenv, python3, gtk4, libadwaita, wrapGAppsHook4, gobject-introspection }:

let
  pythonEnv = python3.withPackages (ps: [ ps.pygobject3 ]);
in
stdenv.mkDerivation {
  pname = "balonix-settings2";
  version = "1.0.0";

  src = ./.;

  nativeBuildInputs = [ wrapGAppsHook4 gobject-introspection ];
  buildInputs = [ pythonEnv gtk4 libadwaita ];

  installPhase = ''
    runHook preInstall

    mkdir -p $out/lib/balonix-settings2 $out/bin
    cp -r *.py *.css *.json pages widgets i18n assets $out/lib/balonix-settings2/ 2>/dev/null || true

    # Zwei Namen, ein Programm: `balonix-settings2` ist der neue Name,
    # `balonix-settings` bleibt als Vertrag bestehen — Keybind (Mod+Shift+S),
    # Radialmenü, Audio-Dienst, Datenschutz-Knopf und der DDC-Regler rufen ihn
    # mit `--page=…` auf. Ein Umbenennen ohne Alias würde diese fünf Stellen
    # lautlos ins Leere laufen lassen.
    for name in balonix-settings2 balonix-settings; do
      cat << PYEOF > $out/bin/$name
#!${pythonEnv}/bin/python3
import os
import sys

live = os.path.expanduser("~/balonixOS/experience/settings")
base = live if os.path.isdir(live) else "$out/lib/balonix-settings2"
sys.path.insert(0, base)
os.chdir(base)

from main import main
sys.exit(main())
PYEOF
      chmod +x $out/bin/$name
    done

    mkdir -p $out/share/applications
    cp org.balonix.Settings2.desktop $out/share/applications/

    mkdir -p $out/share/icons/hicolor/scalable/apps
    if [ -f assets/niri-symbolic.svg ]; then
      cp assets/niri-symbolic.svg $out/share/icons/hicolor/scalable/apps/
    fi

    runHook postInstall
  '';

  meta = with lib; {
    description = "BalonixOS Settings — GTK4 / Libadwaita control center";
    license = licenses.mit;
    platforms = platforms.linux;
    mainProgram = "balonix-settings2";
  };
}
