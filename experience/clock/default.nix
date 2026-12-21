{ lib, stdenv, python3, gtk4, libadwaita, wrapGAppsHook4, gobject-introspection }:

let
  pythonEnv = python3.withPackages (ps: [ ps.pygobject3 ps.pycairo ]);
in
stdenv.mkDerivation {
  pname = "balonix-clock";
  version = "1.0.0";

  src = ./.;

  nativeBuildInputs = [ wrapGAppsHook4 gobject-introspection ];
  buildInputs = [ pythonEnv gtk4 libadwaita ];

  installPhase = ''
    runHook preInstall

    mkdir -p $out/lib/balonix-clock $out/bin
    cp -r *.py *.css tabs assets $out/lib/balonix-clock/ 2>/dev/null || true

    for name in balonix-clock balonix-uhr; do
      cat << PYEOF > $out/bin/$name
#!${pythonEnv}/bin/python3
import os
import sys

live = os.path.expanduser("~/balonixOS/experience/clock")
base = live if os.path.isdir(live) else "$out/lib/balonix-clock"
sys.path.insert(0, base)
os.chdir(base)

from main import main
sys.exit(main())
PYEOF
      chmod +x $out/bin/$name
    done

    mkdir -p $out/share/applications
    cp org.balonix.Clock.desktop $out/share/applications/

    mkdir -p $out/share/icons/hicolor/scalable/apps
    if [ -f assets/org.balonix.Clock.svg ]; then
      cp assets/org.balonix.Clock.svg $out/share/icons/hicolor/scalable/apps/
    fi

    runHook postInstall
  '';

  meta = with lib; {
    description = "Balonix Uhr — GTK4 / Libadwaita Clock, Timer, Focus Pomodoro, Alarms & Stopwatch";
    license = licenses.mit;
    platforms = platforms.linux;
    mainProgram = "balonix-clock";
  };
}
