{ lib, stdenv, python3, gtk4, libadwaita, wrapGAppsHook4, gobject-introspection }:

let
  pythonEnv = python3.withPackages (ps: [ ps.pygobject3 ]);
in
stdenv.mkDerivation {
  pname = "balonix-onboarding";
  version = "1.0.0";

  src = ./.;

  nativeBuildInputs = [ wrapGAppsHook4 gobject-introspection ];
  buildInputs = [ pythonEnv gtk4 libadwaita ];

  installPhase = ''
    runHook preInstall

    mkdir -p $out/lib/balonix-onboarding $out/bin
    cp -r *.py *.css $out/lib/balonix-onboarding/ 2>/dev/null || true

    cat << PYEOF > $out/bin/balonix-onboarding
#!${pythonEnv}/bin/python3
import os
import sys

live = os.path.expanduser("~/balonixOS/experience/onboarding")
base = live if os.path.isdir(live) else "$out/lib/balonix-onboarding"
sys.path.insert(0, base)
os.chdir(base)

from main import main
sys.exit(main())
PYEOF
    chmod +x $out/bin/balonix-onboarding

    mkdir -p $out/share/applications
    cp org.balonix.Onboarding.desktop $out/share/applications/

    runHook postInstall
  '';

  meta = with lib; {
    description = "BalonixOS Onboarding — Guided First-Boot Setup & App Selection (GTK4 / Libadwaita)";
    license = licenses.mit;
    platforms = platforms.linux;
    mainProgram = "balonix-onboarding";
  };
}
