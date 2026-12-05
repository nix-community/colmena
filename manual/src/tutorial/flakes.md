# Usage with Flakes

## Installation

<!-- STABLE_BEGIN -->
`colmena` is included in Nixpkgs beginning with 21.11.

For this tutorial, use the following command to enter an ephemeral environment with the `colmena` command:

```bash
nix shell nixpkgs#colmena
```

If you are interested in trying out the bleeding-edge version of Colmena, Read [the unstable version](https://colmena.cli.rs/unstable) of the Manual for instructions.
<!-- STABLE_END -->

<!-- UNSTABLE_BEGIN -->
<!-- To install the latest stable version, read [the corresponding Manual](https://colmena.cli.rs/stable) for instructions. -->

To quickly try Colmena out, use the following command to enter an ephemeral environment with the latest development version of `colmena`:

```bash
nix shell github:nix-community/colmena
```

To install Colmena to the user profile, use the following command:

```bash
nix profile add github:nix-community/colmena
```

You can also add `github:nix-community/colmena` as an input in your Flake and add the `colmena` package to your `devShell`.

### Unstable Binary Cache

A public binary cache is available at [https://colmena.cachix.org](https://colmena.cachix.org), courtesy of Cachix.
This binary cache contains unstable versions of Colmena built by [GitHub Actions](https://github.com/nix-community/colmena/actions).
<!-- UNSTABLE_END -->

## Basic Configuration

To use with Nix Flakes, create `outputs.colmenaHive` in your `flake.nix` and invoke with the `pkgs.colmena.makeHive` helper function:

```nix
{
  inputs.nixpkgs.url = "github:NixOS/nixpkgs/nixos-unstable";
  outputs = { self, nixpkgs, ... }: {
    colmenaHive = nixpkgs.legacyPackages.x86_64-linux.colmena.makeHive {
      meta = {
        nixpkgs = import nixpkgs {
          system = "x86_64-linux";
          overlays = [];
        };
      };

      host-a = { name, nodes, pkgs, ... }: {
        boot.isContainer = true;
        time.timeZone = nodes.host-b.config.time.timeZone;
      };
      host-b = {
        deployment = {
          targetHost = "somehost.tld";
          targetPort = 1234;
          targetUser = "luser";
        };
        boot.isContainer = true;
        time.timeZone = "America/Los_Angeles";
      };
    };

    # Hive nodes can be re-exposed as NixOS configurations
    nixosConfigurations = nixpkgs.lib.filterAttrs (_: v: v.class == "nixos") self.colmenaHive.nodes;
  };
}
```

The `nixosConfigurations` output exposes the hive's NixOS nodes as regular NixOS configurations in case `nixos-rebuild --flake` is needed (or another deployment system reads from `outputs.nixosConfigurations`).

The helper function `pkgs.colmena.makeHive` is only used for evaluation, i.e. it doesn't matter which system's package set it's invoked from.
Each node's system comes from `meta.nixpkgs` or `meta.nodeNixpkgs`, therefore `nixpkgs.legacyPackages.x86_64-linux.colmena.makeHive` will also works for `aarch64-linux` nodes or any other platforms.

Note that `pkgs.colmena.makeHive` imports the Nix code required for evaluation from the Colmena source pinned in the nixpkgs package definition, thus [import from derivation (IFD)](https://nix.dev/manual/nix/latest/language/import-from-derivation) is required.
Nix allows IFD unless `allow-import-from-derivation` is set to `false` manually.

If you want to follow the latest development, add Colmena to flake `inputs` and use `colmena.lib.makeHive` instead:

```nix
{
  inputs = {
    nixpkgs.url = "github:NixOS/nixpkgs/nixos-unstable";
    colmena.url = "github:nix-community/colmena";
  };
  outputs = { nixpkgs, colmena, ... }: {
    colmenaHive = colmena.lib.makeHive {
      # Same as above
    };
  };
}
```

The full set of `deployment` options can be found [here](../reference/deployment.md).
You can also check out the example in [the main tutorial](index.md) for some inspiration.

Now you are ready to use Colmena! To build the configuration:

```bash
colmena build
```

To build and deploy to all nodes:

```bash
colmena apply
```

## Next Steps

- Head to the [Features](../features/index.md) section to see what else Colmena can do.
- Read more about options available in Colmena in the [Reference](../reference/index.md) section.
