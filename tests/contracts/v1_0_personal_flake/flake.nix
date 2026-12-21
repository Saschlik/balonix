{
  description = "Frozen BalonixOS v1.0 Personal Flake Contract (Never Break User Space CI Fixture)";

  inputs = {
    balonix.url = "github:Saschlik/balonix/alpha";
  };

  outputs = { self, balonix, ... } @ inputs: {
    nixosConfigurations.desktop = balonix.lib.mkBalonixSystem {
      host = ./hosts/desktop;
      extraInputs = inputs;
    };
  };
}
