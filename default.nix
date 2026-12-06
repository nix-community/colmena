{
  pkgs ?
    let
      flakeLock = builtins.fromJSON (builtins.readFile ./flake.lock);
      nixpkgs = builtins.fetchGit {
        url = "https://github.com/nixos/nixpkgs";
        ref = flakeLock.nodes.nixpkgs.original.ref;
        rev = flakeLock.nodes.nixpkgs.locked.rev;
      };
    in
    import nixpkgs {
      config = { };
      overlays = [ ];
    },
}:

pkgs.callPackage ./package.nix { }
