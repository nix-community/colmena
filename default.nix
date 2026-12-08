{
  pkgs ?
    let
      nixpkgs = (builtins.fromJSON (builtins.readFile ./flake.lock)).nodes.nixpkgs.locked;
    in
    import (fetchTarball {
      url = "https://github.com/${nixpkgs.owner}/${nixpkgs.repo}/archive/${nixpkgs.rev}.tar.gz";
      sha256 = nixpkgs.narHash;
    }) { },
  lib ? pkgs.lib,
  stdenv ? pkgs.stdenv,
  rustPlatform ? pkgs.rustPlatform,
  installShellFiles ? pkgs.installShellFiles,
  versionCheckHook ? pkgs.versionCheckHook,
  nix-eval-jobs ? pkgs.nix-eval-jobs,
}:

rustPlatform.buildRustPackage (finalAttrs: {
  pname = "colmena";
  version = (lib.importTOML ./Cargo.toml).package.version;

  __structuredAttrs = true;

  src = lib.fileset.toSource {
    root = ./.;
    fileset =
      lib.fileset.difference (if builtins.pathExists ./.git then lib.fileset.gitTracked ./. else ./.)
        (
          lib.fileset.unions [
            ./.github
            ./default.nix
            ./integration-tests
            ./manual
          ]
        );
  };

  cargoLock.lockFile = ./Cargo.lock;

  buildInputs = [ nix-eval-jobs ];
  env.NIX_EVAL_JOBS = lib.getExe nix-eval-jobs;

  nativeBuildInputs = [ installShellFiles ];

  postInstall = lib.optionalString (stdenv.buildPlatform.canExecute stdenv.hostPlatform) ''
    installShellCompletion --cmd colmena \
      --bash <($out/bin/colmena gen-completions bash) \
      --fish <($out/bin/colmena gen-completions fish) \
      --zsh <($out/bin/colmena gen-completions zsh)
  '';

  doInstallCheck = true;
  nativeInstallCheckInputs = [ versionCheckHook ];

  # Recursive Nix is not stable yet
  doCheck = false;

  passthru = {
    # We guarantee CLI and Nix API stability for the same minor version
    apiVersion = builtins.concatStringsSep "." (lib.take 2 (lib.splitVersion finalAttrs.version));
  };

  meta = {
    description = "Simple, stateless NixOS deployment tool";
    homepage = "https://colmena.cli.rs/${finalAttrs.passthru.apiVersion}";
    downloadPage = "https://github.com/nix-community/colmena";
    changelog = "https://github.com/nix-community/colmena/releases/tag/v${finalAttrs.version}";
    license = lib.licenses.mit;
    maintainers = with lib.maintainers; [
      stepbrobd
      zhaofengli
    ];
    platforms = lib.platforms.linux ++ lib.platforms.darwin;
    mainProgram = "colmena";
  };
})
