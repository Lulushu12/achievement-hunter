{
  description = "Achievement Hunter — local achievement library and in-game notifications";

  inputs.nixpkgs.url = "github:NixOS/nixpkgs/nixos-unstable";

  outputs =
    { self, nixpkgs }:
    let
      system = "x86_64-linux";
      pkgs = nixpkgs.legacyPackages.${system};
    in
    {
      packages.${system} = {
        achievement-hunter = pkgs.callPackage ./nix/package.nix { };
        default = self.packages.${system}.achievement-hunter;
      };
    };
}
